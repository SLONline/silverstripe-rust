//! `SilverStripe\Config\Collections\DeltaConfigCollection` – a nested config: the collection it
//! was made from stays as it is, and changes are kept as deltas applied on get() (by the
//! DeltaMiddleware, in front of the collection's own middlewares).

use std::collections::HashMap;
use std::sync::Mutex;

use super::config_collection_interface::{ConfigCollectionInterface, Exclude};
use super::memory_config_collection::{exists_in, pick, MemoryConfigCollection};
use super::mutable_config_collection_interface::MutableConfigCollectionInterface;
use crate::middleware::delta_middleware::DeltaMiddleware;
use crate::middleware::middleware::Next;
use crate::middleware::middleware_aware::{call_chain, Link, MiddlewareAware};
use crate::value::{ConfigValue, Key, PhpArray};

/// DeltaConfigCollection::REMOVE … ::SET
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaType {
    /// `DeltaConfigCollection::REMOVE`.
    Remove,
    /// `DeltaConfigCollection::MERGE`.
    Merge,
    /// `DeltaConfigCollection::CLEAR`.
    Clear,
    /// `DeltaConfigCollection::REPLACE`.
    Replace,
    /// `DeltaConfigCollection::SET`.
    Set,
}

impl DeltaType {
    /// The PHP constant value (`remove`, `merge`, …).
    pub fn as_str(&self) -> &'static str {
        match self {
            DeltaType::Remove => "remove",
            DeltaType::Merge => "merge",
            DeltaType::Clear => "clear",
            DeltaType::Replace => "replace",
            DeltaType::Set => "set",
        }
    }
}

/// One delta: ['type' => …, 'config' => …]
#[derive(Clone, Debug)]
pub struct Delta {
    /// The delta type.
    pub kind: DeltaType,
    /// The config the delta applies (`None` for `clear`).
    pub config: Option<ConfigValue>,
}

/// `DeltaConfigCollection`: a nested collection that records changes as deltas over its parent.
pub struct DeltaConfigCollection {
    /// the MemoryConfigCollection this one extends
    parent: MemoryConfigCollection,
    delta_middleware: DeltaMiddleware,
    /// lower-cased class => deltas
    deltas: HashMap<String, Vec<Delta>>,
    delta_reset: bool,
    call_cache: Mutex<HashMap<(String, Exclude), PhpArray>>,
}

impl Clone for DeltaConfigCollection {
    fn clone(&self) -> DeltaConfigCollection {
        DeltaConfigCollection {
            parent: self.parent.clone(),
            delta_middleware: self.delta_middleware,
            deltas: self.deltas.clone(),
            delta_reset: self.delta_reset,
            call_cache: Mutex::new(HashMap::new()),
        }
    }
}

impl DeltaConfigCollection {
    /// __construct($trackMetadata = false, $middlewareFlag = 0)
    pub fn new(track_metadata: bool, middleware_flag: i64) -> DeltaConfigCollection {
        DeltaConfigCollection {
            parent: MemoryConfigCollection::with_metadata(track_metadata),
            delta_middleware: DeltaMiddleware::new(middleware_flag),
            deltas: HashMap::new(),
            delta_reset: false,
            call_cache: Mutex::new(HashMap::new()),
        }
    }

    /// createFromCollection($parent, $middlewareFlag): a copy of the collection's config and
    /// middlewares
    pub fn create_from_collection(parent: &MemoryConfigCollection, middleware_flag: i64) -> DeltaConfigCollection {
        let mut c = DeltaConfigCollection::new(false, 0);
        c.parent = parent.clone();
        c.delta_middleware.set_disable_flag(middleware_flag);
        c
    }

    /// getDeltaMiddleware()
    pub fn get_delta_middleware(&self) -> &DeltaMiddleware {
        &self.delta_middleware
    }

    /// getDeltas($class)
    pub fn get_deltas(&self, class: &str) -> Vec<Delta> {
        self.deltas.get(&class.to_lowercase()).cloned().unwrap_or_default()
    }

    /// isDeltaReset($class = null)
    pub fn is_delta_reset(&self, class: Option<&str>) -> bool {
        if self.delta_reset {
            return true;
        }
        let deltas = self.get_deltas(class.unwrap_or(""));
        deltas.first().is_some_and(|d| matches!(d.kind, DeltaType::Replace | DeltaType::Clear))
    }

    /// getClassConfig($class, $excludeMiddleware): the delta middleware first, then the
    /// middlewares of the parent collection, over the raw config
    pub fn get_class_config(&self, class: &str, exclude: Exclude) -> PhpArray {
        if exclude == Exclude::All {
            return self.parent.raw_class_config(class);
        }
        let class_key = class.to_lowercase();
        if let Some(c) = self.call_cache.lock().unwrap().get(&(class_key.clone(), exclude)) {
            return c.clone();
        }
        let delta = |c: &str, e: Exclude, n: Next| self.delta_middleware.get_class_config(self, c, e, n);
        let mut links: Vec<Link> = vec![&delta];
        let others: Vec<Box<dyn Fn(&str, Exclude, Next) -> PhpArray + '_>> = self
            .parent
            .get_middlewares()
            .iter()
            .map(|m| Box::new(move |c: &str, e: Exclude, n: Next| m.get_class_config(c, e, n)) as Box<dyn Fn(&str, Exclude, Next) -> PhpArray>)
            .collect();
        links.extend(others.iter().map(|b| b.as_ref() as Link));
        let result = call_chain(&links, class, exclude, &|c, _| self.parent.raw_class_config(c));
        self.call_cache.lock().unwrap().insert((class_key, exclude), result.clone());
        result
    }

    /// clearDeltas($class = null, $key = null)
    fn clear_deltas(&mut self, class: Option<&str>, key: Option<&str>) {
        self.call_cache.lock().unwrap().clear();
        let Some(class) = class.filter(|c| !c.is_empty()) else {
            self.deltas.clear();
            return;
        };
        let class_key = class.to_lowercase();
        let Some(key) = key.filter(|k| !k.is_empty()) else {
            self.deltas.remove(&class_key);
            return;
        };
        if let Some(list) = self.deltas.get_mut(&class_key) {
            // drop the deltas that only set this one key
            list.retain(|d| match &d.config {
                Some(ConfigValue::Array(a)) => a.len() != 1 || a.get_str(key).is_none_or(|v| v.is_null()),
                _ => true,
            });
        }
    }

    /// addDelta($class, $delta)
    fn add_delta(&mut self, class: &str, delta: Delta) {
        self.deltas.entry(class.to_lowercase()).or_default().push(delta);
        self.call_cache.lock().unwrap().clear();
    }
}

fn single(name: &str, v: ConfigValue) -> ConfigValue {
    ConfigValue::Array([(Key::from_str_key(name), v)].into_iter().collect())
}

impl MiddlewareAware for DeltaConfigCollection {
    /// getMiddlewares() (without the delta middleware, which is not a boxed middleware here)
    fn get_middlewares(&self) -> &[Box<dyn crate::middleware::middleware::Middleware>] {
        self.parent.get_middlewares()
    }

    fn set_middlewares(&mut self, middlewares: Vec<Box<dyn crate::middleware::middleware::Middleware>>) -> Result<(), String> {
        self.call_cache.lock().unwrap().clear();
        self.parent.set_middlewares(middlewares)
    }

    fn add_middleware(&mut self, middleware: Box<dyn crate::middleware::middleware::Middleware>) {
        self.call_cache.lock().unwrap().clear();
        self.parent.add_middleware(middleware)
    }
}

impl ConfigCollectionInterface for DeltaConfigCollection {
    fn get(&self, class: &str, name: Option<&str>, exclude: Exclude) -> Option<ConfigValue> {
        if exclude == Exclude::All && name.is_none_or(str::is_empty) {
            return Some(self.parent.raw_value(class).unwrap_or(ConfigValue::Array(PhpArray::new())));
        }
        pick(self.get_class_config(class, exclude), name)
    }

    fn exists(&self, class: &str, name: Option<&str>, exclude: Exclude) -> bool {
        exists_in(&self.get_class_config(class, exclude), name)
    }

    fn get_all(&self) -> Vec<(String, ConfigValue)> {
        self.parent.get_all()
    }

    fn get_metadata(&self) -> Vec<(String, PhpArray)> {
        self.parent.get_metadata()
    }

    fn get_history(&self) -> Vec<(String, Vec<PhpArray>)> {
        self.parent.get_history()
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

impl MutableConfigCollectionInterface for DeltaConfigCollection {
    fn set(&mut self, class: &str, name: Option<&str>, data: ConfigValue, _metadata: PhpArray) {
        self.clear_deltas(Some(class), name);
        match name.filter(|n| !n.is_empty()) {
            Some(n) => self.add_delta(class, Delta { kind: DeltaType::Set, config: Some(single(n, data)) }),
            None => self.add_delta(class, Delta { kind: DeltaType::Replace, config: Some(data) }),
        }
    }

    fn remove(&mut self, class: &str, name: Option<&str>) {
        self.clear_deltas(Some(class), name);
        match name.filter(|n| !n.is_empty()) {
            Some(n) => self.add_delta(class, Delta { kind: DeltaType::Remove, config: Some(single(n, ConfigValue::Bool(true))) }),
            None => self.add_delta(class, Delta { kind: DeltaType::Clear, config: None }),
        }
    }

    fn remove_all(&mut self) {
        self.delta_reset = true;
        self.clear_deltas(None, None);
    }

    fn merge(&mut self, class: &str, name: Option<&str>, value: PhpArray) {
        let config = match name.filter(|n| !n.is_empty()) {
            Some(n) => single(n, ConfigValue::Array(value)),
            None => ConfigValue::Array(value),
        };
        self.add_delta(class, Delta { kind: DeltaType::Merge, config: Some(config) });
    }
}
