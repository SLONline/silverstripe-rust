//! `SilverStripe\Config\Collections\MemoryConfigCollection` – the config in memory, by lower-cased
//! class name, with the middlewares (inheritance, extensions) applied on get().

use std::collections::HashMap;
use std::sync::Mutex;

use super::config_collection_interface::{ConfigCollectionInterface, Exclude};
use super::mutable_config_collection_interface::MutableConfigCollectionInterface;
use crate::merge_strategy::priority::Priority;
pub use crate::middleware::middleware::Middleware;
use crate::middleware::middleware_aware::MiddlewareAware;
use crate::transformer::transformer_interface::TransformerInterface;
use crate::value::{ConfigValue, Key, PhpArray};

/// `MemoryConfigCollection`: the config by lower-cased class name, with metadata, history and middlewares.
#[derive(Default)]
pub struct MemoryConfigCollection {
    /// lower-cased class => config, in insertion order
    config: Vec<(String, ConfigValue)>,
    index: HashMap<String, usize>,
    metadata: Vec<(String, PhpArray)>,
    history: Vec<(String, Vec<PhpArray>)>,
    track_metadata: bool,
    middlewares: Vec<Box<dyn Middleware>>,
    call_cache: Mutex<HashMap<(String, Exclude), PhpArray>>,
}

/// `clone $collection`
impl Clone for MemoryConfigCollection {
    fn clone(&self) -> MemoryConfigCollection {
        MemoryConfigCollection {
            config: self.config.clone(),
            index: self.index.clone(),
            metadata: self.metadata.clone(),
            history: self.history.clone(),
            track_metadata: self.track_metadata,
            middlewares: self.middlewares.iter().map(|m| m.clone_box()).collect(),
            call_cache: Mutex::new(self.call_cache.lock().unwrap().clone()),
        }
    }
}

impl MemoryConfigCollection {
    /// __construct($trackMetadata = false)
    pub fn new() -> MemoryConfigCollection {
        MemoryConfigCollection::default()
    }

    /// __construct($trackMetadata)
    pub fn with_metadata(track_metadata: bool) -> MemoryConfigCollection {
        MemoryConfigCollection { track_metadata, ..Default::default() }
    }

    /// transform($transformers)
    pub fn transform(&mut self, transformers: &mut [&mut dyn TransformerInterface]) {
        for t in transformers.iter_mut() {
            t.transform(self);
        }
    }

    /// nest(): a copy to modify without changing this collection
    pub fn nest_memory(&self) -> MemoryConfigCollection {
        self.clone()
    }

    fn raw(&self, class_key: &str) -> Option<&ConfigValue> {
        self.index.get(class_key).map(|&i| &self.config[i].1)
    }

    fn raw_mut(&mut self, class_key: &str) -> &mut ConfigValue {
        let i = match self.index.get(class_key) {
            Some(&i) => i,
            None => {
                self.config.push((class_key.to_string(), ConfigValue::Null));
                self.index.insert(class_key.to_string(), self.config.len() - 1);
                self.config.len() - 1
            }
        };
        &mut self.config[i].1
    }

    /// saveMetadata($class, $metadata): the previous metadata and config go to the history
    fn save_metadata(&mut self, class: &str, metadata: PhpArray) {
        if !self.track_metadata {
            return;
        }
        let key = class.to_lowercase();
        let previous = self.metadata.iter().find(|(k, _)| *k == key).map(|(_, m)| m.clone());
        if let (Some(prev), Some(config)) = (previous, self.raw(&key).cloned()) {
            let entry: PhpArray = [(Key::from_str_key("metadata"), ConfigValue::Array(prev)), (Key::from_str_key("value"), config)].into_iter().collect();
            match self.history.iter_mut().find(|(k, _)| *k == key) {
                Some(h) => h.1.insert(0, entry),
                None => self.history.push((key.clone(), vec![entry])),
            }
        }
        match self.metadata.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = metadata,
            None => self.metadata.push((key, metadata)),
        }
    }

    /// The raw class config (`$excludeMiddleware === true`), as an array
    pub fn raw_class_config(&self, class: &str) -> PhpArray {
        match self.raw(&class.to_lowercase()) {
            Some(ConfigValue::Array(a)) => a.clone(),
            // a scalar class config is cast to an array by its users
            Some(v) if !v.is_null() => [(Key::Int(0), v.clone())].into_iter().collect(),
            _ => PhpArray::new(),
        }
    }

    /// getClassConfig($class, $excludeMiddleware)
    pub fn get_class_config(&self, class: &str, exclude: Exclude) -> PhpArray {
        if exclude == Exclude::All {
            return self.raw_class_config(class);
        }
        let class_key = class.to_lowercase();
        if let Some(c) = self.call_cache.lock().unwrap().get(&(class_key.clone(), exclude)) {
            return c.clone();
        }
        let result = self.call_middleware(class, exclude, &|c, _| self.raw_class_config(c));
        self.call_cache.lock().unwrap().insert((class_key, exclude), result.clone());
        result
    }

    /// The raw class config value (getAll()[$class])
    pub fn raw_value(&self, class: &str) -> Option<ConfigValue> {
        self.raw(&class.to_lowercase()).cloned()
    }

    /// Clears the call cache (after a change)
    pub fn clear_call_cache(&self) {
        self.call_cache.lock().unwrap().clear();
    }
}

impl MiddlewareAware for MemoryConfigCollection {
    fn get_middlewares(&self) -> &[Box<dyn Middleware>] {
        &self.middlewares
    }

    fn set_middlewares(&mut self, middlewares: Vec<Box<dyn Middleware>>) -> Result<(), String> {
        self.middlewares = middlewares;
        self.clear_call_cache();
        Ok(())
    }

    fn add_middleware(&mut self, middleware: Box<dyn Middleware>) {
        self.middlewares.push(middleware);
        self.clear_call_cache();
    }
}

/// get() over a class config: the whole config, or one value of it
pub(crate) fn pick(config: PhpArray, name: Option<&str>) -> Option<ConfigValue> {
    match name.filter(|n| !n.is_empty()) {
        Some(n) => config.get_str(n).filter(|v| !v.is_null()).cloned(),
        None => Some(ConfigValue::Array(config)),
    }
}

/// exists() over a class config
pub(crate) fn exists_in(config: &PhpArray, name: Option<&str>) -> bool {
    if config.is_empty() {
        return false;
    }
    match name.filter(|n| !n.is_empty()) {
        Some(n) => config.contains_key(&Key::from_str_key(n)),
        None => true,
    }
}

impl ConfigCollectionInterface for MemoryConfigCollection {
    fn get(&self, class: &str, name: Option<&str>, exclude: Exclude) -> Option<ConfigValue> {
        if exclude == Exclude::All && name.is_none_or(str::is_empty) {
            // the raw class config (a missing class is `[]`)
            return Some(self.raw_value(class).unwrap_or(ConfigValue::Array(PhpArray::new())));
        }
        pick(self.get_class_config(class, exclude), name)
    }

    fn exists(&self, class: &str, name: Option<&str>, exclude: Exclude) -> bool {
        exists_in(&self.get_class_config(class, exclude), name)
    }

    fn get_all(&self) -> Vec<(String, ConfigValue)> {
        self.config.clone()
    }

    fn get_metadata(&self) -> Vec<(String, PhpArray)> {
        if !self.track_metadata {
            return vec![];
        }
        self.metadata.clone()
    }

    fn get_history(&self) -> Vec<(String, Vec<PhpArray>)> {
        if !self.track_metadata {
            return vec![];
        }
        self.history.clone()
    }

    fn nest(&self) -> Box<dyn ConfigCollectionInterface> {
        Box::new(self.clone())
    }

    fn as_mutable(&mut self) -> Option<&mut dyn MutableConfigCollectionInterface> {
        Some(self)
    }

    fn clone_box(&self) -> Box<dyn ConfigCollectionInterface> {
        Box::new(self.clone())
    }
}

impl MutableConfigCollectionInterface for MemoryConfigCollection {
    fn set(&mut self, class: &str, name: Option<&str>, data: ConfigValue, metadata: PhpArray) {
        self.save_metadata(class, metadata);
        let class_key = class.to_lowercase();
        match name.filter(|n| !n.is_empty()) {
            Some(n) => {
                let slot = self.raw_mut(&class_key);
                if !matches!(slot, ConfigValue::Array(_)) {
                    *slot = ConfigValue::Array(PhpArray::new());
                }
                if let ConfigValue::Array(a) = slot {
                    a.insert(Key::from_str_key(n), data);
                }
            }
            None => *self.raw_mut(&class_key) = data,
        }
        self.clear_call_cache();
    }

    fn remove(&mut self, class: &str, name: Option<&str>) {
        let class_key = class.to_lowercase();
        match name.filter(|n| !n.is_empty()) {
            Some(n) => {
                if let Some(&i) = self.index.get(&class_key) {
                    if let ConfigValue::Array(a) = &mut self.config[i].1 {
                        a.remove(&Key::from_str_key(n));
                    }
                }
            }
            None => {
                if let Some(i) = self.index.remove(&class_key) {
                    self.config.remove(i);
                    for v in self.index.values_mut() {
                        if *v > i {
                            *v -= 1;
                        }
                    }
                }
            }
        }
        // the middlewares of other classes may have read it: the whole cache goes
        self.clear_call_cache();
    }

    fn remove_all(&mut self) {
        self.config.clear();
        self.index.clear();
        self.metadata.clear();
        self.history.clear();
        self.clear_call_cache();
    }

    fn merge(&mut self, class: &str, name: Option<&str>, value: PhpArray) {
        let existing = match name.filter(|n| !n.is_empty()) {
            Some(n) => self.raw_class_config(class).get_str(n).cloned(),
            // a missing class is `[]` (is_array)
            None => Some(self.raw_value(class).unwrap_or(ConfigValue::Array(PhpArray::new()))),
        };
        let value = match existing {
            Some(ConfigValue::Array(existing)) => Priority::merge_array(value, existing),
            _ => value,
        };
        self.set(class, name, ConfigValue::Array(value), PhpArray::new());
    }
}
