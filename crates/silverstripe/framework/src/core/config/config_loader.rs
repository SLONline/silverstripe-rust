//! `SilverStripe\Core\Config\ConfigLoader` – the stack of config collections; the last one is
//! the active config (Config::inst())

use std::sync::{Arc, OnceLock, RwLock};

use ::config::collections::config_collection_interface::ConfigCollectionInterface;

use super::core_config_factory::CoreConfigFactory;
use crate::core::environment::Environment;
use crate::manifest::module_manifest::ModuleManifest;
use crate::php_serialize::PhpValue;

/// `SilverStripe\Core\Config\ConfigLoader`: the stack of config collections; the last one is active.
#[derive(Default)]
pub struct ConfigLoader {
    manifests: RwLock<Vec<Arc<dyn ConfigCollectionInterface>>>,
}

impl ConfigLoader {
    /// inst()
    pub fn inst() -> &'static ConfigLoader {
        static I: OnceLock<ConfigLoader> = OnceLock::new();
        I.get_or_init(ConfigLoader::default)
    }

    /// getManifest(). With no manifest pushed yet the core config of the project is built, which
    /// is what CoreKernel::bootConfigs() pushes in PHP before anything reads the config.
    pub fn get_manifest(&self) -> Arc<dyn ConfigCollectionInterface> {
        if let Some(m) = self.manifests.read().unwrap().last() {
            return m.clone();
        }
        let mut manifests = self.manifests.write().unwrap();
        if manifests.is_empty() {
            manifests.push(Arc::from(default_root()));
        }
        manifests.last().unwrap().clone()
    }

    /// hasManifest()
    pub fn has_manifest(&self) -> bool {
        !self.manifests.read().unwrap().is_empty()
    }

    /// pushManifest()
    pub fn push_manifest(&self, manifest: Box<dyn ConfigCollectionInterface>) {
        self.manifests.write().unwrap().push(Arc::from(manifest));
    }

    /// popManifest()
    pub fn pop_manifest(&self) -> Option<Arc<dyn ConfigCollectionInterface>> {
        self.manifests.write().unwrap().pop()
    }

    /// countManifests()
    pub fn count_manifests(&self) -> usize {
        self.manifests.read().unwrap().len()
    }

    /// Whether the active manifest is a MutableConfigCollectionInterface
    pub fn is_mutable(&self) -> bool {
        self.get_manifest().is_mutable()
    }

    /// The active manifest to change in place (copied first while others still hold it)
    pub fn modify_manifest<R>(&self, f: impl FnOnce(&mut dyn ConfigCollectionInterface) -> R) -> R {
        self.get_manifest();
        let mut manifests = self.manifests.write().unwrap();
        let top = manifests.last_mut().unwrap();
        if let Some(c) = Arc::get_mut(top) {
            return f(c);
        }
        let mut copy = top.clone_box();
        let result = f(copy.as_mut());
        *top = Arc::from(copy);
        result
    }
}

/// CoreConfigFactory::createRoot() of the project at the default base path, its core built in the
/// module order the manifest finder found them (the kernel builds the config before
/// ModuleManifest::sort())
fn default_root() -> Box<dyn ConfigCollectionInterface> {
    let base = crate::default_base_path().to_string_lossy().into_owned();
    let environment = match Environment::get_env("SS_ENVIRONMENT_TYPE") {
        Some(PhpValue::Str(s)) if !s.is_empty() => s,
        _ => "live".to_string(),
    };
    let modules = ModuleManifest::new(&base);
    Box::new(CoreConfigFactory::new(&base, &environment).create_root(modules))
}
