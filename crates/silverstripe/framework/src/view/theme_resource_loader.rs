//! SilverStripe\View\ThemeResourceLoader – the theme paths of a theme list (`$public`, a theme in
//! `themes/`, `vendor/module:theme`, `/path`, `$default`), the templates and themed resources in them

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use super::public_themes::PublicThemes;
use super::theme_list::ThemeList;
use super::theme_manifest::ThemeManifest;
use crate::core::path::Path as SsPath;
use crate::manifest::module_loader::ModuleLoader;

/// THEMES_DIR
const THEMES_DIR: &str = "themes";

/// the themes of a set, as found when the loader was made
struct ThemesOf(Vec<String>);

impl ThemeList for ThemesOf {
    fn get_themes(&self) -> Vec<String> {
        self.0.clone()
    }
}

/// `SilverStripe\View\ThemeResourceLoader`: finds templates and themed resources in the theme and module folders.
pub struct ThemeResourceLoader {
    /// The base path of the application
    base_path: PathBuf,
    /// List of template "sets" that contain a test manifest, and have an alias. E.g. '$default'
    sets: HashMap<String, Arc<dyn ThemeList + Send + Sync>>,
    /// the themes this loader searches (SSViewer::get_themes() of its renders)
    theme_names: Vec<String>,
    /// template folders in precedence order (the `templates` folder of every theme path)
    template_roots: Vec<PathBuf>,
    /// theme paths relative to the base path (getThemePaths() of `theme_names`)
    theme_paths: Vec<String>,
    /// the theme paths given as themes by new() (the rest are module folders)
    own_themes: usize,
    /// findTemplate() cache (ThemeResourceLoader.cache)
    cache: RwLock<HashMap<String, Option<PathBuf>>>,
}

impl ThemeResourceLoader {
    /// a loader over theme folders and module folders (relative to or under `base_path`)
    pub fn new(base_path: PathBuf, themes: Vec<String>, module_dirs: Vec<PathBuf>) -> Self {
        let own_themes = themes.len();
        let mut theme_paths = themes.clone();
        for m in &module_dirs {
            theme_paths.push(m.strip_prefix(&base_path).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| m.to_string_lossy().into_owned()));
        }
        let mut l = ThemeResourceLoader {
            base_path,
            sets: HashMap::new(),
            theme_names: themes,
            template_roots: vec![],
            theme_paths: vec![],
            own_themes,
            cache: RwLock::new(HashMap::new()),
        };
        l.set_theme_paths(theme_paths);
        l
    }

    /// __construct($base) with the sets of CoreKernel::bootManifests() (`$default`: the ThemeManifest
    /// of the modules, `$public`: PublicThemes) searching `themes` (SSViewer.themes)
    pub fn with_themes(base_path: PathBuf, themes: &[&str]) -> Self {
        let mut l = ThemeResourceLoader {
            base_path: base_path.clone(),
            sets: HashMap::new(),
            theme_names: themes.iter().map(|t| t.to_string()).collect(),
            template_roots: vec![],
            theme_paths: vec![],
            own_themes: 0,
            cache: RwLock::new(HashMap::new()),
        };
        // ModuleLoader::inst()->getManifest()->getModules()
        let modules = ModuleLoader::inst().get_manifest().map(|m| m.get_modules().map(|m| m.get_path().to_string()).collect()).unwrap_or_default();
        let mut manifest = ThemeManifest::new(&base_path.to_string_lossy(), Some("app"), modules);
        manifest.init(false, false, None);
        // the manifest's themes (its cache is not shared between the server's threads)
        l.add_set("$default", Arc::new(ThemesOf(manifest.get_themes())));
        l.add_set("$public", Arc::new(PublicThemes));
        let paths = l.get_theme_paths(None).into_iter().map(|p| p.unwrap_or_default()).collect();
        l.set_theme_paths(paths);
        l.own_themes = l.theme_paths.len();
        l
    }

    fn set_theme_paths(&mut self, paths: Vec<String>) {
        self.template_roots = paths.iter().map(|t| self.base_path.join(t).join("templates")).collect();
        self.theme_paths = paths;
        self.cache.write().unwrap().clear();
    }

    /// addSet($set, ThemeList $manifest)
    pub fn add_set(&mut self, set: &str, manifest: Arc<dyn ThemeList + Send + Sync>) {
        self.sets.insert(set.to_string(), manifest);
    }

    /// getSet($set)
    pub fn get_set(&self, set: &str) -> Option<Arc<dyn ThemeList + Send + Sync>> {
        self.sets.get(set).cloned()
    }

    /// getBase()
    pub fn get_base(&self) -> &Path {
        &self.base_path
    }

    /// The base path of the application (same as `get_base()`).
    pub fn base_path(&self) -> &Path {
        &self.base_path
    }

    /// the theme folders given to new() (the frontend themes)
    pub fn themes(&self) -> &[String] {
        &self.theme_paths[..self.own_themes]
    }

    /// The `templates` folders searched, in precedence order.
    pub fn template_roots(&self) -> &[PathBuf] {
        &self.template_roots
    }

    /// getPath($identifier): the path of a theme relative to the base path; `/path` as it is, a bare
    /// name in `themes/`, `vendor/module` and `vendor/module:theme` (`:/path`) in the module
    pub fn get_path(&self, identifier: &str) -> Result<String, String> {
        let slash_pos = identifier.find('/');
        let parts: Vec<&str> = identifier.splitn(2, ':').collect();
        // If identifier starts with "/", it's a path from root
        if slash_pos == Some(0) {
            if parts.len() > 1 {
                return Err(format!("Invalid theme identifier {identifier}"));
            }
            return Ok(SsPath::normalise(identifier, true));
        }
        // If there is no slash / colon it's a legacy theme
        if slash_pos.is_none() && parts.len() == 1 {
            return SsPath::join(&[THEMES_DIR, identifier]);
        }
        // Extract from <vendor>/<module>:<theme> format.
        let module_name = parts[0];
        let module_path = match ModuleLoader::get_module(module_name) {
            Some(module) => module.get_relative_path(),
            // strstr('/', $moduleName): the module name is a part of '/' ('' or '/') only
            None if !module_name.is_empty() && "/".contains(module_name) => parts[0].split_once('/').map(|(_, p)| p.to_string()).unwrap_or_default(),
            // trigger_error("No module named {$moduleName} found. Assuming path {$modulePath}", E_USER_WARNING)
            None => module_name.to_string(),
        };
        // Parse relative path for this theme within this module
        let theme = parts.get(1).copied().unwrap_or("");
        let subpath = if theme.is_empty() || theme == "0" {
            String::new()
        } else if theme.starts_with('/') {
            // Absolute path within this module
            theme.trim_end_matches('/').to_string()
        } else {
            // Use theme in subdir
            format!("/themes/{theme}")
        };
        Ok(SsPath::normalise(&format!("{module_path}{subpath}"), true))
    }

    /// getThemePaths($themes): the paths of the themes, a set's themes in its place
    pub fn get_theme_paths(&self, themes: Option<&[String]>) -> Vec<Result<String, String>> {
        let themes = themes.unwrap_or(&self.theme_names);
        let mut paths = vec![];
        for themename in themes {
            // Expand theme sets
            let subthemes = match self.get_set(themename) {
                Some(set) => set.get_themes(),
                None => vec![themename.clone()],
            };
            // Resolve paths
            for theme in subthemes {
                paths.push(self.get_path(&theme));
            }
        }
        paths
    }

    /// findTemplate() – candidates outer, theme roots inner; `kind` is e.g. `Layout` / `Includes`.
    /// Returns the template file.
    pub fn find_template(&self, candidates: &[&str], kind: Option<&str>) -> Option<PathBuf> {
        let cache_key = format!("{:?}:{}", kind, candidates.join(","));
        if let Some(t) = self.cache.read().unwrap().get(&cache_key) {
            return t.clone();
        }
        let mut found = None;
        'outer: for cand in candidates {
            // str_replace('\\', '/') + explode('/')
            let parts: Vec<&str> = cand.split(['\\', '/']).collect();
            let (ns, name) = parts.split_at(parts.len() - 1);
            let mut rel = PathBuf::new();
            for p in ns {
                rel.push(p);
            }
            if let Some(k) = kind {
                rel.push(k);
            }
            rel.push(format!("{}.ss", name[0]));
            for root in &self.template_roots {
                let f = root.join(&rel);
                if f.is_file() {
                    found = Some(f);
                    break 'outer;
                }
            }
        }
        self.cache.write().unwrap().insert(cache_key, found.clone());
        found
    }

    /// findThemedResource($resource): the first theme path with the file; the path relative to the
    /// base path
    pub fn find_themed_resource(&self, file: &str) -> Option<String> {
        self.find_themed_resource_in(file, &self.theme_paths)
    }

    fn find_themed_resource_in(&self, resource: &str, paths: &[String]) -> Option<String> {
        for theme_path in paths {
            let relative_path = SsPath::join(&[theme_path, resource]).ok()?;
            if self.base_path.join(&relative_path).exists() {
                return Some(relative_path);
            }
        }
        None
    }

    /// findThemedResource($resource, $themes) for a theme list
    pub fn find_themed_resource_for(&self, resource: &str, themes: &[String]) -> Option<String> {
        let paths: Vec<String> = self.get_theme_paths(Some(themes)).into_iter().filter_map(Result::ok).collect();
        self.find_themed_resource_in(resource, &paths)
    }

    /// findThemedCSS()
    pub fn find_themed_css(&self, name: &str) -> Option<String> {
        let name = if name.ends_with(".css") { name.to_string() } else { format!("{name}.css") };
        self.find_themed_resource(&format!("css/{name}")).or_else(|| self.find_themed_resource(&name))
    }

    /// findThemedCSS($name, $themes)
    pub fn find_themed_css_for(&self, name: &str, themes: &[String]) -> Option<String> {
        let name = if name.ends_with(".css") { name.to_string() } else { format!("{name}.css") };
        self.find_themed_resource_for(&format!("css/{name}"), themes).or_else(|| self.find_themed_resource_for(&name, themes))
    }

    /// findThemedJavascript()
    pub fn find_themed_javascript(&self, name: &str) -> Option<String> {
        let name = if name.ends_with(".js") { name.to_string() } else { format!("{name}.js") };
        self.find_themed_resource(&format!("javascript/{name}")).or_else(|| self.find_themed_resource(&name))
    }

    /// get_template_global_variables()
    pub fn get_template_global_variables() -> &'static [&'static str] {
        &["themedResourceURL"]
    }

    /// flush(): the findTemplate() cache
    pub fn flush(&self) {
        self.cache.write().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_paths_like_php() {
        // PHP 8.5: ThemeManifest(BASE_PATH, 'app')->getThemes(), ThemeResourceLoader::getPath()
        let base = crate::default_base_path().canonicalize().unwrap();
        if !ModuleLoader::inst().has_manifest() {
            ModuleLoader::inst().push_manifest(crate::manifest::module_manifest::ModuleManifest::new(&base.to_string_lossy()));
        }
        crate::core::base_kernel::BaseKernel::sort_modules();
        let l = ThemeResourceLoader::with_themes(base, &["$public", "startup-theme", "$default"]);
        let default: Vec<String> = [
            "asset-admin", "reports", "session-manager", "siteconfig", "versioned", "versioned-admin", "cms", "admin", "assets", "framework",
        ]
        .iter()
        .map(|m| format!("/vendor/silverstripe/{m}"))
        .collect();
        assert_eq!(l.get_set("$default").unwrap().get_themes(), default);
        assert_eq!(l.get_set("$public").unwrap().get_themes(), vec!["/public"]);
        for (t, p) in [
            ("$public", "themes/$public"),
            ("silverstripe/admin:client", "vendor/silverstripe/admin/themes/client"),
            ("/app", "app"),
            ("simple", "themes/simple"),
            ("silverstripe/admin", "vendor/silverstripe/admin"),
            ("app", "themes/app"),
            ("silverstripe/admin:/client/", "vendor/silverstripe/admin/client"),
        ] {
            assert_eq!(l.get_path(t).unwrap(), p, "{t}");
        }
        assert!(l.get_path("/a:b").is_err());
        assert_eq!(l.get_theme_paths(None)[0], Ok("public".into()));
        assert_eq!(l.get_theme_paths(None)[1], Ok("themes/startup-theme".into()));
    }
}
