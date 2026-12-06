//! `SilverStripe\Config\Collections\CachedConfigCollection` – the root config: built once by the
//! collection creator (or read from the cache) on first use; nesting goes through the nest
//! factory (a DeltaConfigCollection in the framework).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::config_collection_interface::{ConfigCollectionInterface, Exclude};
use super::memory_config_collection::MemoryConfigCollection;
use super::mutable_config_collection_interface::MutableConfigCollectionInterface;
use crate::middleware::middleware::Middleware;
use crate::middleware::middleware_aware::MiddlewareAware;
use crate::value::{ConfigValue, PhpArray};

/// CachedConfigCollection::CACHE_KEY
pub const CACHE_KEY: &str = "__CACHE__";

/// The cache of the built collection (`Psr\SimpleCache\CacheInterface`)
pub trait CacheInterface: Send + Sync {
    /// `CacheInterface::get()`: the cached collection under `key`, if any.
    fn get(&self, key: &str) -> Option<MemoryConfigCollection>;
    /// `CacheInterface::set()`: caches the collection under `key`.
    fn set(&self, key: &str, value: &MemoryConfigCollection);
    /// `CacheInterface::clear()`: removes every cached entry.
    fn clear(&self);
}

/// A cache in the process
#[derive(Default)]
pub struct MemoryCache(Mutex<HashMap<String, MemoryConfigCollection>>);

impl CacheInterface for MemoryCache {
    fn get(&self, key: &str) -> Option<MemoryConfigCollection> {
        self.0.lock().unwrap().get(key).cloned()
    }

    fn set(&self, key: &str, value: &MemoryConfigCollection) {
        self.0.lock().unwrap().insert(key.to_string(), value.clone());
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// The collection creator (`setCollectionCreator()`): builds the config when it is not cached.
pub type CollectionCreator = Arc<dyn Fn() -> MemoryConfigCollection + Send + Sync>;
/// The nest factory: makes the nested collection of `nest()` from the built collection.
pub type NestFactory = Arc<dyn Fn(&MemoryConfigCollection) -> Box<dyn ConfigCollectionInterface> + Send + Sync>;

/// `CachedConfigCollection`: the root config collection, built lazily and cached.
#[derive(Default)]
pub struct CachedConfigCollection {
    cache: Option<Arc<dyn CacheInterface>>,
    collection: Mutex<Option<Arc<MemoryConfigCollection>>>,
    collection_creator: Option<CollectionCreator>,
    flush: bool,
    /// the thread bootstrapping the config (PHP's $building flag; a re-entry from it is the infinite loop)
    building: Mutex<Option<std::thread::ThreadId>>,
    /// other threads wait here while one builds
    build_lock: Mutex<()>,
    nest_factory: Option<NestFactory>,
}

impl Clone for CachedConfigCollection {
    fn clone(&self) -> CachedConfigCollection {
        CachedConfigCollection {
            cache: self.cache.clone(),
            collection: Mutex::new(self.collection.lock().unwrap().clone()),
            collection_creator: self.collection_creator.clone(),
            flush: self.flush,
            building: Mutex::new(None),
            build_lock: Mutex::new(()),
            nest_factory: self.nest_factory.clone(),
        }
    }
}

impl CachedConfigCollection {
    /// create()
    pub fn create() -> CachedConfigCollection {
        CachedConfigCollection::default()
    }

    /// getNestFactory()
    pub fn get_nest_factory(&self) -> Option<&NestFactory> {
        self.nest_factory.as_ref()
    }

    /// setNestFactory($factory)
    pub fn set_nest_factory(&mut self, factory: NestFactory) -> &mut Self {
        self.nest_factory = Some(factory);
        self
    }

    /// getCollection(): built on first use (or read from the cache unless flushing)
    pub fn get_collection(&self) -> Arc<MemoryConfigCollection> {
        if let Some(c) = self.collection.lock().unwrap().as_ref() {
            return c.clone();
        }
        if !self.flush {
            if let Some(c) = self.cache.as_ref().and_then(|cache| cache.get(CACHE_KEY)) {
                let c = Arc::new(c);
                *self.collection.lock().unwrap() = Some(c.clone());
                return c;
            }
        }
        let me = std::thread::current().id();
        if *self.building.lock().unwrap() == Some(me) {
            panic!("Infinite loop detected. Config could not be bootstrapped.");
        }
        let _guard = self.build_lock.lock().unwrap_or_else(|e| e.into_inner());
        // another thread may have built it meanwhile
        if let Some(c) = self.collection.lock().unwrap().as_ref() {
            return c.clone();
        }
        *self.building.lock().unwrap() = Some(me);
        let built = self.collection_creator.as_ref().map(|f| f()).unwrap_or_default();
        *self.building.lock().unwrap() = None;
        if let Some(cache) = &self.cache {
            cache.set(CACHE_KEY, &built);
        }
        let mut slot = self.collection.lock().unwrap();
        slot.get_or_insert_with(|| Arc::new(built)).clone()
    }

    /// setCache($cache)
    pub fn set_cache(&mut self, cache: Arc<dyn CacheInterface>) -> &mut Self {
        if self.flush {
            cache.clear();
        }
        self.cache = Some(cache);
        self
    }

    /// setCollectionCreator($collectionCreator)
    pub fn set_collection_creator(&mut self, creator: CollectionCreator) -> &mut Self {
        self.collection_creator = Some(creator);
        self
    }

    /// getCollectionCreator()
    pub fn get_collection_creator(&self) -> Option<&CollectionCreator> {
        self.collection_creator.as_ref()
    }

    /// getCache()
    pub fn get_cache(&self) -> Option<&Arc<dyn CacheInterface>> {
        self.cache.as_ref()
    }

    /// setFlush($flush)
    pub fn set_flush(&mut self, flush: bool) -> &mut Self {
        self.flush = flush;
        if flush {
            if let Some(c) = &self.cache {
                c.clear();
            }
        }
        self
    }

    /// getFlush()
    pub fn get_flush(&self) -> bool {
        self.flush
    }
}

impl MiddlewareAware for CachedConfigCollection {
    fn get_middlewares(&self) -> &[Box<dyn Middleware>] {
        &[]
    }

    fn set_middlewares(&mut self, _middlewares: Vec<Box<dyn Middleware>>) -> Result<(), String> {
        Err("Please apply middleware to collection factory via setCollectionCreator()".into())
    }

    fn add_middleware(&mut self, _middleware: Box<dyn Middleware>) {}
}

impl ConfigCollectionInterface for CachedConfigCollection {
    fn get(&self, class: &str, name: Option<&str>, exclude: Exclude) -> Option<ConfigValue> {
        self.get_collection().get(class, name, exclude)
    }

    fn exists(&self, class: &str, name: Option<&str>, exclude: Exclude) -> bool {
        self.get_collection().exists(class, name, exclude)
    }

    fn get_all(&self) -> Vec<(String, ConfigValue)> {
        self.get_collection().get_all()
    }

    fn get_metadata(&self) -> Vec<(String, PhpArray)> {
        self.get_collection().get_metadata()
    }

    fn get_history(&self) -> Vec<(String, Vec<PhpArray>)> {
        self.get_collection().get_history()
    }

    /// nest(): through the nest factory, else a copy of the collection
    fn nest(&self) -> Box<dyn ConfigCollectionInterface> {
        let collection = self.get_collection();
        match &self.nest_factory {
            Some(f) => f(&collection),
            None => collection.nest(),
        }
    }

    fn is_mutable(&self) -> bool {
        false
    }

    /// not mutable: Config::modify() nests it
    fn as_mutable(&mut self) -> Option<&mut dyn MutableConfigCollectionInterface> {
        None
    }

    fn clone_box(&self) -> Box<dyn ConfigCollectionInterface> {
        Box::new(self.clone())
    }
}
