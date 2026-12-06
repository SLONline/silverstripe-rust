//! `SilverStripe\Config\Middleware\DeltaMiddleware` – applies the deltas of a
//! DeltaConfigCollection (set, merge, remove, clear, replace) over the class config. The
//! collection is passed in by the collection itself (PHP keeps a back reference to it).

use super::middleware::Next;
use super::middleware_common::MiddlewareCommon;
use crate::collections::config_collection_interface::Exclude;
use crate::collections::delta_config_collection::{Delta, DeltaConfigCollection, DeltaType};
use crate::merge_strategy::priority::Priority;
use crate::value::{ConfigValue, Key, PhpArray};

/// `DeltaMiddleware`: the middleware of a DeltaConfigCollection.
#[derive(Clone, Copy, Debug, Default)]
pub struct DeltaMiddleware {
    /// The disable flag.
    pub common: MiddlewareCommon,
}

impl DeltaMiddleware {
    /// __construct($collection, $disableFlag = 0)
    pub fn new(disable_flag: i64) -> DeltaMiddleware {
        DeltaMiddleware { common: MiddlewareCommon::new(disable_flag) }
    }

    /// setDisableFlag()
    pub fn set_disable_flag(&mut self, flag: i64) -> &mut Self {
        self.common.set_disable_flag(flag);
        self
    }

    /// getClassConfig($class, $excludeMiddleware, $next)
    pub fn get_class_config(&self, collection: &DeltaConfigCollection, class: &str, exclude: Exclude, next: Next) -> PhpArray {
        if !self.common.enabled(exclude) {
            return next(class, exclude);
        }
        let mut config = if collection.is_delta_reset(Some(class)) { PhpArray::new() } else { next(class, exclude) };
        for delta in collection.get_deltas(class) {
            config = apply_delta(config, &delta);
        }
        config
    }
}

/// array_merge($a, $b): int keys renumbered, string keys of `$b` replace
pub(crate) fn array_merge(a: PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in a.iter().chain(b.iter()) {
        match k {
            Key::Int(_) => out.push(v.clone()),
            k => out.insert(k.clone(), v.clone()),
        }
    }
    out
}

fn as_array(v: &Option<ConfigValue>) -> PhpArray {
    match v {
        Some(ConfigValue::Array(a)) => a.clone(),
        Some(v) if !v.is_null() => [(Key::Int(0), v.clone())].into_iter().collect(),
        _ => PhpArray::new(),
    }
}

/// applyDelta($config, $delta)
fn apply_delta(config: PhpArray, delta: &Delta) -> PhpArray {
    match delta.kind {
        DeltaType::Set => array_merge(config, &as_array(&delta.config)),
        DeltaType::Merge => Priority::merge_array(as_array(&delta.config), config),
        DeltaType::Clear => PhpArray::new(),
        DeltaType::Replace => as_array(&delta.config),
        DeltaType::Remove => {
            let remove = as_array(&delta.config);
            config.iter().filter(|(k, _)| !remove.contains_key(k)).cloned().collect()
        }
    }
}
