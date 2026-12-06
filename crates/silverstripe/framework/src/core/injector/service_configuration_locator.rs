//! `SilverStripe\Core\Injector\ServiceConfigurationLocator`

use ::config::value::ConfigValue;

/// `SilverStripe\Core\Injector\ServiceConfigurationLocator`: finds the configuration of a named service.
pub trait ServiceConfigurationLocator: Send + Sync {
    /// locateConfigFor($name): the service's config (an array spec or a class name), if any
    fn locate_config_for(&self, name: &str) -> Option<ConfigValue>;

    /// `clone $locator`
    fn clone_box(&self) -> Box<dyn ServiceConfigurationLocator>;
}
