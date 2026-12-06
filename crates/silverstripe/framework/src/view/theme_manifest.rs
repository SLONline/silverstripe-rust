//! SilverStripe\View\ThemeManifest – the `$default` theme set: every module folder that holds a
//! `templates` folder

use std::path::Path;

use sha1::{Digest, Sha1};

use crate::core::cache::{cache_args, CacheFactory, CacheInterface};
use crate::manifest::manifest_file_finder::ManifestFileFinder;
use crate::php_serialize::{Key, PhpValue};

// ThemeList, PublicThemes and MissingTemplateException have their own files
pub use super::missing_template_exception::MissingTemplateException;
pub use super::public_themes::PublicThemes;
pub use super::theme_list::ThemeList;

/// SilverStripe\View\ThemeManifest
pub struct ThemeManifest {
    /// the project base path (without a trailing slash)
    pub base: String,
    /// the project folder (`project` of the manifest), if any
    pub project: Option<String>,
    /// the module folders (ModuleLoader::inst()->getManifest()->getModules()), in manifest order
    pub modules: Vec<String>,
    cache: Option<Box<dyn CacheInterface>>,
    cache_key: String,
    themes: Option<Vec<String>>,
}

/// ThemeManifest::TEMPLATES_DIR
pub const TEMPLATES_DIR: &str = "templates";

impl ThemeManifest {
    /// `new ThemeManifest($base, $project)` over the given module folders (no cache yet).
    pub fn new(base: &str, project: Option<&str>, modules: Vec<String>) -> ThemeManifest {
        ThemeManifest { base: base.trim_end_matches('/').into(), project: project.map(Into::into), modules, cache: None, cache_key: String::new(), themes: None }
    }

    /// init(): the themes from the cache (namespace `thememanifest[_tests]`), else regenerated
    pub fn init(&mut self, include_tests: bool, force_regen: bool, cache_factory: Option<&dyn CacheFactory>) {
        if let Some(factory) = cache_factory {
            let ns = format!("thememanifest{}", if include_tests { "_tests" } else { "" });
            self.cache = factory.create("Psr\\SimpleCache\\CacheInterface.thememanifest", &cache_args(&ns, 0)).ok();
        }
        self.cache_key = self.get_cache_key(include_tests);
        let cached = self.cache.as_ref().filter(|_| !force_regen).map(|c| c.get(&self.cache_key, PhpValue::Null));
        match cached {
            Some(PhpValue::Array(items)) if !items.is_empty() => {
                self.themes = Some(items.into_iter().map(|(_, v)| v.to_php_string()).collect());
            }
            _ => self.regenerate(include_tests),
        }
    }

    /// getBase()
    pub fn get_base(&self) -> &str {
        &self.base
    }

    /// getCacheKey(): `sha1("manifest-<base>-<project>-<includeTests>")`
    pub fn get_cache_key(&self, include_tests: bool) -> String {
        let s = format!("manifest-{}-{}-{}", self.base, self.project.as_deref().unwrap_or(""), include_tests as u8);
        Sha1::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// regenerate(): walk every module (no themes, node_modules or tests) for `templates` folders
    pub fn regenerate(&mut self, include_tests: bool) {
        let finder = ManifestFileFinder { ignore_tests: !include_tests, include_themes: false };
        let mut themes = vec![];
        for module in &self.modules {
            finder.find_dirs(Path::new(module), &["node_modules", "themes"], &mut |basename, pathname, _depth| {
                if let Some(t) = self.handle_directory(basename, pathname) {
                    themes.push(t);
                }
            });
        }
        if let Some(cache) = &self.cache {
            let value = PhpValue::Array(themes.iter().enumerate().map(|(i, t)| (Key::Int(i as i64), PhpValue::str(t.as_str()))).collect());
            cache.set(&self.cache_key, value, None);
        }
        self.themes = Some(themes);
    }

    /// handleDirectory(): a `templates` folder adds its parent, relative to the base, as a theme
    pub fn handle_directory(&self, basename: &str, pathname: &Path) -> Option<String> {
        if basename != TEMPLATES_DIR {
            return None;
        }
        let parent = pathname.parent()?.to_string_lossy().into_owned();
        let rel = parent.get(self.base.len()..).unwrap_or("");
        Some(format!("/{}", rel.trim_matches(['/', '\\'])))
    }

    /// setProject()
    pub fn set_project(&mut self, project: &str) -> &mut Self {
        self.project = Some(project.into());
        self
    }
}

impl ThemeList for ThemeManifest {
    fn get_themes(&self) -> Vec<String> {
        self.themes.clone().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_template_folders() {
        let base = std::env::temp_dir().join(format!("ss-rust-thememanifest-{}", std::process::id()));
        let module = base.join("vendor/acme/mod");
        for d in ["_config", "templates/Includes", "client/templates", "node_modules/x/templates", "tests/templates", "themes/t/templates"] {
            std::fs::create_dir_all(module.join(d)).unwrap();
        }
        let mut m = ThemeManifest::new(&base.to_string_lossy(), Some("app"), vec![module.to_string_lossy().into_owned()]);
        m.init(false, false, None);
        assert_eq!(m.get_themes(), vec!["/vendor/acme/mod".to_string(), "/vendor/acme/mod/client".into()]);
        m.init(true, true, None);
        assert_eq!(m.get_themes(), vec!["/vendor/acme/mod".to_string(), "/vendor/acme/mod/client".into(), "/vendor/acme/mod/tests".into()]);
        assert_eq!(m.get_cache_key(false).len(), 40);
        assert_eq!(PublicThemes.get_themes(), vec!["/public".to_string()]);
    }
}

/// `SS_THEMES_BASE=<base> SS_THEMES_MODULES=<file with a module path per line> cargo test -- --ignored theme_manifest`
/// prints the `$default` themes of an install (for a comparison with PHP's ThemeManifest)
#[cfg(test)]
#[test]
#[ignore]
fn theme_manifest_of_install() {
    let base = std::env::var("SS_THEMES_BASE").unwrap();
    let modules = std::fs::read_to_string(std::env::var("SS_THEMES_MODULES").unwrap()).unwrap().lines().map(String::from).collect();
    let mut m = ThemeManifest::new(&base, Some("app"), modules);
    m.init(false, true, None);
    println!("THEMES\n{}", m.get_themes().join("\n"));
}
