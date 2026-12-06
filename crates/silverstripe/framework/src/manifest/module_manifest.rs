//! `SilverStripe\Core\Manifest\ModuleManifest` – the modules of the project in the order the
//! manifest finder found them; sort() orders them by `ModuleManifest.module_priority`.

use std::path::Path;

use super::manifest_file_finder::ManifestFileFinder;
use super::module::Module;
use super::priority_sorter::PrioritySorter;

/// ModuleManifest::PROJECT_KEY
pub const PROJECT_KEY: &str = "$project";

/// `ModuleManifest`: the modules of the project, by name.
#[derive(Clone, Debug, Default)]
pub struct ModuleManifest {
    base: String,
    modules: Vec<(String, Module)>,
}

impl ModuleManifest {
    /// __construct($base) + init(): the modules found under the base path
    pub fn new(base: &str) -> ModuleManifest {
        let mut m = ModuleManifest { base: base.trim_end_matches('/').to_string(), modules: vec![] };
        m.regenerate(false);
        m
    }

    /// regenerate($includeTests)
    pub fn regenerate(&mut self, include_tests: bool) {
        self.modules.clear();
        let finder = ManifestFileFinder { ignore_tests: !include_tests, include_themes: false };
        let base = self.base.clone();
        let mut found = vec![];
        finder.find_with_dirs(Path::new(&base), &mut |_, _, _| {}, &mut |basename, pathname, depth| {
            if finder.is_directory_module(basename, pathname, depth) {
                found.push(pathname.to_string_lossy().into_owned());
            }
        });
        for p in found {
            self.add_module(&p);
        }
        let base_name = Path::new(&base).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if finder.is_directory_module(&base_name, Path::new(&base), 0) {
            self.add_module(&base);
        }
    }

    /// addModule($path): the first module of a name wins (the same name elsewhere is an error in PHP)
    pub fn add_module(&mut self, path: &str) {
        let module = Module::new(path, &self.base);
        let name = module.get_name();
        if !self.modules.iter().any(|(n, _)| *n == name) {
            self.modules.push((name, module));
        }
    }

    /// moduleExists($name)
    pub fn module_exists(&self, name: &str) -> bool {
        self.get_module(name).is_some()
    }

    /// getModule($name): by name, or a short name (case-insensitive) without a vendor
    pub fn get_module(&self, name: &str) -> Option<&Module> {
        if let Some((_, m)) = self.modules.iter().find(|(n, _)| n == name) {
            return Some(m);
        }
        if !name.contains('/') {
            return self.modules.iter().map(|(_, m)| m).find(|m| m.get_short_name().eq_ignore_ascii_case(name));
        }
        None
    }

    /// getModules()
    pub fn get_modules(&self) -> impl Iterator<Item = &Module> {
        self.modules.iter().map(|(_, m)| m)
    }

    /// sort(): `module_priority` (uninherited) with `project` as the `$project` variable, by the
    /// `PrioritySorter.modulesorter` service (its rest key)
    pub fn sort(&mut self, module_priority: Vec<String>, project: Option<&str>) {
        let mut sorter = PrioritySorter::new(std::mem::take(&mut self.modules), module_priority);
        // Injector::createWithArgs(PrioritySorter::class . '.modulesorter'): the service's properties
        let injector = crate::core::injector::injector::Injector::inst();
        if let Some(spec) = injector.get_service_spec("SilverStripe\\Core\\Manifest\\PrioritySorter.modulesorter", true) {
            if let Some(::config::value::ConfigValue::Array(props)) = spec.get_str("properties") {
                for (k, v) in props.iter() {
                    if k.as_string().eq_ignore_ascii_case("RestKey") {
                        if let Ok(crate::core::injector::factory::InjectorValue::Value(v)) = injector.convert_service_property(v) {
                            sorter.set_rest_key((!v.is_empty()).then(|| v.to_php_string()).as_deref());
                        }
                    }
                }
            }
        }
        if let Some(p) = project.filter(|p| !p.is_empty()) {
            sorter.set_variable(PROJECT_KEY, p);
        }
        self.modules = sorter.get_sorted_list();
    }

    /// getModuleByPath($path): the deepest module containing the path (the root module last)
    pub fn get_module_by_path(&self, path: &str) -> Option<&Module> {
        let path = std::fs::canonicalize(path).ok()?.to_string_lossy().into_owned();
        let mut root = None;
        for m in self.get_modules() {
            if let Ok(mp) = std::fs::canonicalize(m.get_path()) {
                let mp = mp.to_string_lossy().trim_end_matches('/').to_string();
                let p = path.trim_end_matches('/').to_string();
                if mp != p && !format!("{p}/").to_lowercase().starts_with(&format!("{mp}/").to_lowercase()) {
                    continue;
                }
            }
            if m.get_relative_path().is_empty() {
                root = Some(m);
            } else {
                return Some(m);
            }
        }
        root
    }
}
