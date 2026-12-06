//! `SilverStripe\Core\Config\Configurable` – config() of a class

use ::config::value::ConfigValue;

use super::config::Config;
use super::config_for_class::ConfigForClass;

/// `SilverStripe\Core\Config\Configurable`: `config()` and `uninherited()` of a class.
pub trait Configurable {
    /// the PHP class name (get_called_class())
    const CLASS_NAME: &'static str;

    /// config()
    fn config() -> ConfigForClass {
        Config::for_class(Self::CLASS_NAME)
    }

    /// uninherited($name)
    fn uninherited(&self, name: &str) -> Option<ConfigValue> {
        Self::config().uninherited(name)
    }
}
