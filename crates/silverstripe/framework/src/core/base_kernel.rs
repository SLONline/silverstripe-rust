//! `SilverStripe\Core\BaseKernel` – the base path, the environment type and the manifest boot

use super::config::config::Config;
use super::config::config_loader::ConfigLoader;
use super::config::core_config_factory::CoreConfigFactory;
use super::environment::Environment;
use super::injector::injector::Injector;
use super::injector::injector_loader::InjectorLoader;
use super::kernel::{DEV, LIVE, TEST};
use crate::manifest::module_loader::ModuleLoader;
use crate::manifest::module_manifest::ModuleManifest;
use crate::php_serialize::PhpValue;

/// `SilverStripe\Core\BaseKernel`: the base path, the environment type and the manifest boot shared by the kernels.
pub struct BaseKernel {
    pub(crate) environment: Option<String>,
    pub(crate) base_path: String,
    pub(crate) include_tests: bool,
    booted: bool,
}

impl BaseKernel {
    /// __construct($basePath): the root injector and the (unsorted) module manifest are pushed
    pub fn new(base_path: &str) -> BaseKernel {
        let base_path = base_path.trim_end_matches('/').to_string();
        InjectorLoader::inst().push_manifest(Injector::new());
        ModuleLoader::inst().push_manifest(ModuleManifest::new(&base_path));
        BaseKernel { environment: None, base_path, include_tests: false, booted: false }
    }

    /// bootManifests($flush): the core config is built from the modules in the order they were
    /// found (the cached root config's creator runs before sort()); then the modules are sorted
    /// by `ModuleManifest.module_priority`
    pub fn boot_manifests(&mut self, _flush: bool) {
        if !ConfigLoader::inst().has_manifest() {
            if let Some(modules) = ModuleLoader::inst().get_manifest() {
                let root = CoreConfigFactory::new(&self.base_path, &self.get_environment()).create_root((*modules).clone());
                ConfigLoader::inst().push_manifest(Box::new(root));
            }
        }
        Self::sort_modules();
    }

    /// ModuleManifest::sort(): `module_priority` (uninherited) with the `project` variable
    pub fn sort_modules() {
        let config = Config::for_class("SilverStripe\\Core\\Manifest\\ModuleManifest");
        let order: Vec<String> = match config.uninherited("module_priority") {
            Some(::config::value::ConfigValue::Array(a)) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
            _ => vec![],
        };
        let project = config.get("project", ::config::collections::config_collection_interface::Exclude::NONE).map(|p| p.to_php_string());
        ModuleLoader::inst().update_manifest(|m| m.sort(order, project.as_deref()));
    }

    /// bootConfigs(): ModuleManifest::activateConfig() includes the modules' `_config.php`
    /// files, which are PHP; nothing to run here
    pub fn boot_configs(&mut self) {}

    /// getEnvironment(): set explicitly, else SS_ENVIRONMENT_TYPE, else live
    pub fn get_environment(&self) -> String {
        if let Some(e) = self.environment.as_ref().filter(|e| !e.is_empty()) {
            return e.clone();
        }
        match Environment::get_env("SS_ENVIRONMENT_TYPE") {
            Some(PhpValue::Str(s)) if !s.is_empty() && s != "0" => s,
            _ => LIVE.to_string(),
        }
    }

    /// setEnvironment($environment)
    pub fn set_environment(&mut self, environment: &str) -> Result<(), String> {
        if ![DEV, TEST, LIVE].contains(&environment) {
            return Err("Director::set_environment_type passed '{$environment}'.  It should be passed dev, test, or live".replace("{$environment}", environment));
        }
        self.environment = Some(environment.to_string());
        Ok(())
    }

    /// getBasePath()
    pub fn get_base_path(&self) -> &str {
        &self.base_path
    }

    /// getIncludeTests()
    pub fn get_include_tests(&self) -> bool {
        self.include_tests
    }

    /// getBooted()
    pub fn get_booted(&self) -> bool {
        self.booted
    }

    /// setBooted()
    pub fn set_booted(&mut self, booted: bool) {
        self.booted = booted;
    }
}
