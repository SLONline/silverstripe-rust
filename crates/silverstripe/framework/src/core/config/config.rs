//! `SilverStripe\Core\Config\Config` – the active config collection and its nesting

use std::sync::Arc;

use ::config::collections::config_collection_interface::ConfigCollectionInterface;
use ::config::collections::config_collection_interface::Exclude;
use ::config::collections::mutable_config_collection_interface::MutableConfigCollectionInterface;
use ::config::value::{ConfigValue, PhpArray};

use super::config_for_class::ConfigForClass;
use super::config_loader::ConfigLoader;

/// `SilverStripe\Core\Config\Config`: static access to the active config collection.
pub struct Config;

impl Config {
    /// Config::UNINHERITED: the class's own config only
    pub const UNINHERITED: i64 = 1;
    /// Config::EXCLUDE_EXTRA_SOURCES: without the config of extensions
    pub const EXCLUDE_EXTRA_SOURCES: i64 = 4;
    /// Config::NO_DELTAS
    pub const NO_DELTAS: i64 = 8;

    /// inst()
    pub fn inst() -> Arc<dyn ConfigCollectionInterface> {
        ConfigLoader::inst().get_manifest()
    }

    /// The class config through the active collection's middlewares, as an array
    /// (`(array)Config::inst()->get($class, null, $excludeMiddleware)`)
    pub fn class_config(class: &str, exclude: Exclude) -> PhpArray {
        match Config::inst().get(class, None, exclude) {
            Some(ConfigValue::Array(a)) => a,
            Some(v) if !v.is_null() => [(::config::value::Key::Int(0), v)].into_iter().collect(),
            _ => PhpArray::new(),
        }
    }

    /// modify(): the active collection if it is mutable, else a nested one (which is)
    pub fn modify<R>(f: impl FnOnce(&mut dyn MutableConfigCollectionInterface) -> R) -> R {
        let loader = ConfigLoader::inst();
        if !loader.is_mutable() {
            Config::nest();
        }
        loader.modify_manifest(|c| f(c.as_mutable().expect("Nested config could not be made mutable")))
    }

    /// nest(): pushes a nested copy of the active config
    pub fn nest() -> Arc<dyn ConfigCollectionInterface> {
        let new = Config::inst().nest();
        ConfigLoader::inst().push_manifest(new);
        Config::inst()
    }

    /// unnest(): pops the nested config (the root one stays: PHP warns about mis-matched nesting)
    pub fn unnest() -> Arc<dyn ConfigCollectionInterface> {
        let loader = ConfigLoader::inst();
        if loader.count_manifests() <= 1 {
            eprintln!("Unable to unnest root Config, please make sure you don't have mis-matched nest/unnest");
        } else {
            loader.pop_manifest();
        }
        Config::inst()
    }

    /// forClass($class)
    pub fn for_class(class: &str) -> ConfigForClass {
        ConfigForClass::new(class)
    }

    /// tests that nest or modify the global config stack run one at a time
    #[cfg(test)]
    pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// withConfig($callback): runs the callback against a nested config, unnested afterwards
    pub fn with_config<R>(callback: impl FnOnce() -> R) -> R {
        struct Unnest;
        impl Drop for Unnest {
            fn drop(&mut self) {
                Config::unnest();
            }
        }
        Config::nest();
        let _guard = Unnest;
        callback()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Config::modify() on the cached root nests a DeltaConfigCollection; unnest() drops the change
    #[test]
    fn modify_nests_delta_and_unnest_restores() {
        let _lock = Config::test_lock();
        let class = "SilverStripe\\Admin\\ModelAdmin";
        Config::with_config(|| {
            let before = Config::for_class(class).get_int("page_length");
            assert_eq!(before, Some(30));
            Config::for_class(class).set("page_length", ConfigValue::Int(7));
            assert_eq!(Config::for_class(class).get_int("page_length"), Some(7));
            // inherited by subclasses through the InheritanceMiddleware of the nested config
            assert_eq!(Config::for_class("SilverStripe\\Admin\\ModelAdmin").get_int("page_length"), Some(7));
            Config::for_class(class).remove("page_length");
            assert_eq!(Config::for_class(class).get_int("page_length"), None);
        });
        assert_eq!(Config::for_class(class).get_int("page_length"), Some(30));
        assert!(!Config::inst().is_mutable());
    }
}
