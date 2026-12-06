//! `SilverStripe\Config\Collections\ConfigCollectionInterface` – reading a config collection

use super::mutable_config_collection_interface::MutableConfigCollectionInterface;
use crate::value::{ConfigValue, PhpArray};

/// `SilverStripe\Config\Collections\ConfigCollectionInterface`: read access to a config collection.
pub trait ConfigCollectionInterface: Send + Sync {
    /// get($class, $name, $excludeMiddleware): the class config, or one of its values (None = null)
    fn get(&self, class: &str, name: Option<&str>, exclude_middleware: Exclude) -> Option<ConfigValue>;
    /// exists($class, $name, $excludeMiddleware)
    fn exists(&self, class: &str, name: Option<&str>, exclude_middleware: Exclude) -> bool;
    /// getAll(): the raw config by lower-cased class
    fn get_all(&self) -> Vec<(String, ConfigValue)>;
    /// getMetadata()
    fn get_metadata(&self) -> Vec<(String, PhpArray)>;
    /// getHistory()
    fn get_history(&self) -> Vec<(String, Vec<PhpArray>)>;
    /// nest(): a copy that can be changed without changing this collection
    fn nest(&self) -> Box<dyn ConfigCollectionInterface>;
    /// `$collection instanceof MutableConfigCollectionInterface`, without borrowing it mutably
    fn is_mutable(&self) -> bool {
        true
    }
    /// `$collection instanceof MutableConfigCollectionInterface`
    fn as_mutable(&mut self) -> Option<&mut dyn MutableConfigCollectionInterface>;
    /// `clone $collection`
    fn clone_box(&self) -> Box<dyn ConfigCollectionInterface>;
}

/// `$excludeMiddleware`: `true` (no middleware) or the int flags of the middlewares to skip
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Exclude {
    /// `true`: no middleware is applied.
    All,
    /// The flags of the middlewares to skip (`0`: all are applied).
    Flags(i64),
}

impl Exclude {
    /// No middleware excluded (`$excludeMiddleware = 0`).
    pub const NONE: Exclude = Exclude::Flags(0);
}
