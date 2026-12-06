//! `SilverStripe\Core\Injector\InjectorLoader` – the stack of injectors; the last one is active

use std::sync::{Arc, OnceLock, RwLock};

use super::injector::Injector;

/// InjectorLoader::NO_MANIFESTS_AVAILABLE
pub const NO_MANIFESTS_AVAILABLE: &str = "No injector manifests available";

/// `SilverStripe\Core\Injector\InjectorLoader`: the stack of injectors; the last one is `Injector::inst()`.
#[derive(Default)]
pub struct InjectorLoader {
    manifests: RwLock<Vec<Arc<Injector>>>,
}

impl InjectorLoader {
    /// inst()
    pub fn inst() -> &'static InjectorLoader {
        static I: OnceLock<InjectorLoader> = OnceLock::new();
        I.get_or_init(InjectorLoader::default)
    }

    /// getManifest(). With none pushed yet the root injector is created, as CoreKernel::boot()
    /// pushes it in PHP before anything asks for a service.
    pub fn get_manifest(&self) -> Arc<Injector> {
        if let Some(m) = self.manifests.read().unwrap().last() {
            return m.clone();
        }
        let mut manifests = self.manifests.write().unwrap();
        if manifests.is_empty() {
            manifests.push(Arc::new(Injector::new()));
        }
        manifests.last().unwrap().clone()
    }

    /// hasManifest()
    pub fn has_manifest(&self) -> bool {
        !self.manifests.read().unwrap().is_empty()
    }

    /// pushManifest()
    pub fn push_manifest(&self, manifest: Injector) {
        self.manifests.write().unwrap().push(Arc::new(manifest));
    }

    /// popManifest()
    pub fn pop_manifest(&self) -> Option<Arc<Injector>> {
        self.manifests.write().unwrap().pop()
    }

    /// countManifests()
    pub fn count_manifests(&self) -> usize {
        self.manifests.read().unwrap().len()
    }
}
