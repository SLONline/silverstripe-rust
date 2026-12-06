//! `SilverStripe\Core\Manifest\ClassLoader` – the stack of class manifests (a test may push its own)
//! and the lookup of the file of a class through it. Rust classes are compiled in, so loading a
//! class only finds its file.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

use super::class_manifest::ClassManifest;

struct Entry {
    exclusive: bool,
    instance: Arc<ClassManifest>,
}

/// `ClassLoader`: the stack of class manifests used to find the file of a class.
pub struct ClassLoader {
    /// protected $manifests: ['exclusive' => bool, 'instance' => ClassManifest]
    manifests: RwLock<Vec<Entry>>,
}

impl ClassLoader {
    fn empty() -> ClassLoader {
        ClassLoader { manifests: RwLock::new(vec![]) }
    }

    /// inst(): the loader, with the project's manifest (ClassManifest::inst()) at the bottom
    pub fn inst() -> &'static ClassLoader {
        static L: OnceLock<ClassLoader> = OnceLock::new();
        L.get_or_init(ClassLoader::empty)
    }

    /// getManifest(): the top manifest
    pub fn get_manifest(&self) -> Option<Arc<ClassManifest>> {
        self.manifests.read().unwrap().last().map(|e| e.instance.clone())
    }

    /// hasManifest()
    pub fn has_manifest(&self) -> bool {
        !self.manifests.read().unwrap().is_empty()
    }

    /// pushManifest(ClassManifest $manifest, $exclusive = true): an exclusive manifest hides the
    /// ones below it from getItemPath()
    pub fn push_manifest(&self, manifest: Arc<ClassManifest>, exclusive: bool) {
        self.manifests.write().unwrap().push(Entry { exclusive, instance: manifest });
    }

    /// popManifest()
    pub fn pop_manifest(&self) -> Option<Arc<ClassManifest>> {
        self.manifests.write().unwrap().pop().map(|e| e.instance)
    }

    /// registerAutoloader(): nothing to register, the classes are compiled in
    pub fn register_autoloader(&self) {}

    /// loadClass($class): the file of the class (PHP require_once's it)
    pub fn load_class(&self, class: &str) -> Option<PathBuf> {
        self.get_item_path(class)
    }

    /// getItemPath($class): from the top manifest down to the first exclusive one
    pub fn get_item_path(&self, class: &str) -> Option<PathBuf> {
        for manifest in self.manifests.read().unwrap().iter().rev() {
            if let Some(path) = manifest.instance.get_item_path(class) {
                return Some(path.to_path_buf());
            }
            if manifest.exclusive {
                break;
            }
        }
        None
    }

    /// init($includeTests = false, $forceRegen = false): (re)build every manifest
    pub fn init(&self, include_tests: bool, force_regen: bool) {
        let mut manifests = self.manifests.write().unwrap();
        for entry in manifests.iter_mut() {
            let mut m = ClassManifest::new(entry.instance.base());
            m.init(include_tests, force_regen);
            entry.instance = Arc::new(m);
        }
        drop(manifests);
        self.register_autoloader();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_and_exclusive_lookup() {
        let l = ClassLoader::empty();
        assert!(!l.has_manifest());
        let base = crate::default_base_path();
        if !base.join("vendor").is_dir() {
            return;
        }
        let mut m = ClassManifest::new(&base);
        m.init(false, false);
        l.push_manifest(Arc::new(m), true);
        assert!(l.get_item_path("SilverStripe\\Control\\Director").is_some_and(|p| p.ends_with("Director.php")));
        // an empty exclusive manifest on top hides the project's classes
        l.push_manifest(Arc::new(ClassManifest::new(&base)), true);
        assert_eq!(l.get_item_path("SilverStripe\\Control\\Director"), None);
        l.pop_manifest();
        l.push_manifest(Arc::new(ClassManifest::new(&base)), false);
        assert!(l.get_item_path("SilverStripe\\Control\\Director").is_some());
    }
}
