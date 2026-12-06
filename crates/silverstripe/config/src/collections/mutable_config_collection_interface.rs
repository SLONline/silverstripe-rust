//! `SilverStripe\Config\Collections\MutableConfigCollectionInterface` – changing a config collection

use super::config_collection_interface::ConfigCollectionInterface;
use crate::value::{ConfigValue, PhpArray};

/// `SilverStripe\Config\Collections\MutableConfigCollectionInterface`: a config collection that can be changed.
pub trait MutableConfigCollectionInterface: ConfigCollectionInterface {
    /// set($class, $name, $data, $metadata)
    fn set(&mut self, class: &str, name: Option<&str>, data: ConfigValue, metadata: PhpArray);
    /// remove($class, $name)
    fn remove(&mut self, class: &str, name: Option<&str>);
    /// removeAll()
    fn remove_all(&mut self);
    /// merge($class, $name, $value)
    fn merge(&mut self, class: &str, name: Option<&str>, value: PhpArray);
}
