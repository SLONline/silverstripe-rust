//! `SilverStripe\Core\Manifest\VersionProvider` – the version of the installed modules (`CMS Recipe:
//! 6.3.0`) from composer's installed.json, cached per base path and module

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use crate::core::config::config::Config;

/// PHP class name `SilverStripe\Core\Manifest\VersionProvider`, the config key of this class.
pub const CLASS: &str = "SilverStripe\\Core\\Manifest\\VersionProvider";

/// the `VersionProvider.modules` default when the config has none
pub const MODULES: &[(&str, &str)] = &[("silverstripe/framework", "Framework")];

/// CacheInterface.VersionProvider
static CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// `VersionProvider`: the versions of the installed modules for a project.
pub struct VersionProvider<'a> {
    /// The project base path (where `vendor/composer/installed.json` lives).
    pub base_path: &'a Path,
}

impl VersionProvider<'_> {
    /// getModules(): `VersionProvider.modules` (module => title), else the framework
    pub fn get_modules(&self) -> &'static [(&'static str, &'static str)] {
        static MODULES_CONFIG: OnceLock<&'static [(&'static str, &'static str)]> = OnceLock::new();
        MODULES_CONFIG.get_or_init(|| {
            let modules = Config::for_class(CLASS).get_string_map("modules");
            if modules.is_empty() {
                return MODULES;
            }
            let leaked: Vec<(&'static str, &'static str)> =
                modules.into_iter().map(|(m, t)| (&*Box::leak(m.into_boxed_str()), &*Box::leak(t.into_boxed_str()))).collect();
            Box::leak(leaked.into_boxed_slice())
        })
    }

    /// getCacheKey($module = '_all')
    fn get_cache_key(&self, module: &str) -> String {
        format!("{}{module}", self.base_path.display()).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
    }

    /// getCachedValue($key)
    fn get_cached_value(key: &str) -> String {
        CACHE.lock().unwrap().as_ref().and_then(|c| c.get(key).cloned()).unwrap_or_default()
    }

    /// setCacheValue($key, $value)
    fn set_cache_value(key: &str, value: &str) {
        CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key.to_string(), value.to_string());
    }

    /// getVersion(): "Title: version" of the installed modules, the last one of each vendor
    pub fn get_version(&self) -> String {
        let key = self.get_cache_key("_all");
        let cached = Self::get_cached_value(&key);
        if !cached.is_empty() {
            return cached;
        }
        let version = self.get_version_uncached();
        if !version.is_empty() {
            Self::set_cache_value(&key, &version);
        }
        version
    }

    fn get_version_uncached(&self) -> String {
        let modules = self.get_modules();
        let names: Vec<&str> = modules.iter().map(|m| m.0).collect();
        let lock = self.get_module_version_from_composer(&names);
        let mut versions: Vec<(&str, &str, String)> = vec![];
        for (module, title) in modules {
            if let Some((_, v)) = lock.iter().find(|(m, _)| m == module) {
                versions.push((module, title, v.clone()));
            }
        }
        // filterModules(): the last module of each vendor wins (recipes are listed after modules)
        static RE: OnceLock<regex::Regex> = OnceLock::new();
        let re = RE.get_or_init(|| regex::Regex::new(r"^([a-z0-9\-]+)/([a-z0-9\-]+)$").unwrap());
        let mut by_account: Vec<(&str, (&str, &str, String))> = vec![];
        for v in versions {
            let Some(account) = re.captures(v.0).map(|m| m.get(1).unwrap().as_str()) else { continue };
            match by_account.iter_mut().find(|(a, _)| *a == account) {
                Some(e) => e.1 = v,
                None => by_account.push((account, v)),
            }
        }
        by_account.into_iter().map(|(_, (_, title, v))| format!("{title}: {v}")).collect::<Vec<_>>().join(", ")
    }

    /// getModuleVersion($module)
    pub fn get_module_version(&self, module: &str) -> String {
        let key = self.get_cache_key(module);
        let cached = Self::get_cached_value(&key);
        if !cached.is_empty() {
            return cached;
        }
        let version = self.get_module_version_from_composer(&[module]).into_iter().next().map(|(_, v)| v).unwrap_or_default();
        if !version.is_empty() {
            Self::set_cache_value(&key, &version);
        }
        version
    }

    /// VersionProvider::getModuleVersionFromComposer(): InstalledVersions::getPrettyVersion()
    pub fn get_module_version_from_composer(&self, modules: &[&str]) -> Vec<(String, String)> {
        let Ok(s) = std::fs::read_to_string(self.base_path.join("vendor/composer/installed.json")) else { return vec![] };
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&s) else { return vec![] };
        let pkgs = j.get("packages").unwrap_or(&j).as_array().cloned().unwrap_or_default();
        let mut out = vec![];
        for m in modules {
            if let Some(p) = pkgs.iter().find(|p| p["name"] == *m) {
                out.push((m.to_string(), p["version"].as_str().unwrap_or("").to_string()));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_like_php() {
        // PHP 8.5: getModules() of the config, getVersion() "CMS Recipe: 6.3.0", admin 3.3.0
        let base = crate::default_base_path();
        let vp = VersionProvider { base_path: &base };
        assert_eq!(
            vp.get_modules(),
            &[
                ("silverstripe/framework", "Framework"),
                ("silverstripe/recipe-core", "Core Recipe"),
                ("silverstripe/cms", "CMS"),
                ("silverstripe/recipe-cms", "CMS Recipe")
            ]
        );
        assert_eq!(vp.get_version(), "CMS Recipe: 6.3.0");
        assert_eq!(vp.get_module_version("silverstripe/admin"), "3.3.0");
        assert_eq!(vp.get_module_version("nope/x"), "");
    }
}
