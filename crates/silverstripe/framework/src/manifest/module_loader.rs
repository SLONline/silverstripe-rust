//! `SilverStripe\Core\Manifest\ModuleLoader` – the stack of module manifests; the last one is active

use std::sync::{Arc, OnceLock, RwLock};

use super::module::Module;
use super::module_manifest::ModuleManifest;

/// `ModuleLoader`: the stack of module manifests.
#[derive(Default)]
pub struct ModuleLoader {
    manifests: RwLock<Vec<Arc<ModuleManifest>>>,
}

impl ModuleLoader {
    /// inst()
    pub fn inst() -> &'static ModuleLoader {
        static I: OnceLock<ModuleLoader> = OnceLock::new();
        I.get_or_init(ModuleLoader::default)
    }

    /// getModule($module)
    pub fn get_module(module: &str) -> Option<Module> {
        Self::inst().get_manifest()?.get_module(module).cloned()
    }

    /// getManifest()
    pub fn get_manifest(&self) -> Option<Arc<ModuleManifest>> {
        self.manifests.read().unwrap().last().cloned()
    }

    /// hasManifest()
    pub fn has_manifest(&self) -> bool {
        !self.manifests.read().unwrap().is_empty()
    }

    /// pushManifest()
    pub fn push_manifest(&self, manifest: ModuleManifest) {
        self.manifests.write().unwrap().push(Arc::new(manifest));
    }

    /// popManifest()
    pub fn pop_manifest(&self) -> Option<Arc<ModuleManifest>> {
        self.manifests.write().unwrap().pop()
    }

    /// countManifests()
    pub fn count_manifests(&self) -> usize {
        self.manifests.read().unwrap().len()
    }

    /// Replaces the active manifest (ModuleManifest::sort() changes it in place in PHP)
    pub fn update_manifest(&self, f: impl FnOnce(&mut ModuleManifest)) {
        let mut m = self.manifests.write().unwrap();
        if let Some(top) = m.last_mut() {
            f(Arc::make_mut(top));
        }
    }
}
