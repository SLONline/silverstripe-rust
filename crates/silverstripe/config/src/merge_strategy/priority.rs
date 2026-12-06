//! `SilverStripe\Config\MergeStrategy\Priority` – merges config of a higher priority into the
//! collection: arrays are merged recursively (int keys appended), anything else replaces.

use crate::collections::config_collection_interface::Exclude;
use crate::collections::mutable_config_collection_interface::MutableConfigCollectionInterface;
use crate::value::{ConfigValue, Key, PhpArray};

/// `SilverStripe\Config\MergeStrategy\Priority`.
pub struct Priority;

impl Priority {
    /// merge($mine, $theirs): `$mine` is class => (value, metadata)
    pub fn merge(mine: Vec<(Key, ConfigValue, PhpArray)>, theirs: &mut dyn MutableConfigCollectionInterface) {
        for (class, value, metadata) in mine {
            let class = class.as_string();
            // normaliseItem(): a null value becomes ''
            let value = if value.is_null() { ConfigValue::Str(String::new()) } else { value };
            // isset($theirValue): a missing class is `[]`, which is set
            let Some(their_value) = theirs.get(&class, None, Exclude::All).filter(|v| !v.is_null()) else {
                theirs.set(&class, None, value, metadata);
                continue;
            };
            let value = match (value, their_value) {
                (ConfigValue::Array(v), ConfigValue::Array(t)) => ConfigValue::Array(Self::merge_array(v, t)),
                (v, _) => v,
            };
            let metadata = if metadata.is_empty() {
                theirs.get_metadata().into_iter().find(|(k, _)| *k == class.to_lowercase()).map(|(_, m)| m).unwrap_or(metadata)
            } else {
                metadata
            };
            theirs.set(&class, None, value, metadata);
        }
    }

    /// mergeArray($highPriority, $lowPriority)
    pub fn merge_array(high: PhpArray, mut low: PhpArray) -> PhpArray {
        for (key, value) in high.iter().cloned() {
            let nested = match (&key, &value, low.get(&key)) {
                (Key::Str(_), ConfigValue::Array(_), Some(ConfigValue::Array(_))) => true,
                _ => false,
            };
            if !nested {
                match key {
                    Key::Int(_) => low.push(value),
                    k => low.insert(k, value),
                }
                continue;
            }
            let (ConfigValue::Array(h), Some(ConfigValue::Array(l))) = (value, low.get(&key).cloned()) else { unreachable!() };
            low.insert(key, ConfigValue::Array(Self::merge_array(h, l)));
        }
        low
    }
}
