//! silverstripe/config: the config collection (MemoryConfigCollection), the Priority merge strategy
//! and the YAML transformer that loads `_config/*.yml` in Before/After order with Only/Except rules.

pub mod collections;
pub mod exceptions;
pub mod merge_strategy;
pub mod middleware;
pub mod top_sort;
pub mod transformer;
pub mod value;

pub use value::{ConfigValue, Key, PhpArray};
