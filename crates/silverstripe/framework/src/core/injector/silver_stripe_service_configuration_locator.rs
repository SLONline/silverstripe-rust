//! `SilverStripe\Core\Injector\SilverStripeServiceConfigurationLocator` – service specs from the
//! `SilverStripe\Core\Injector\Injector` config, with `%$Other` aliases followed

use std::collections::HashMap;
use std::sync::Mutex;

use ::config::collections::config_collection_interface::Exclude;
use ::config::value::{ConfigValue, Key, PhpArray};

use super::service_configuration_locator::ServiceConfigurationLocator;
use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;

/// `SilverStripeServiceConfigurationLocator`: reads service specs from the `Injector` config, caching them per name.
#[derive(Default)]
pub struct SilverStripeServiceConfigurationLocator {
    configs: Mutex<HashMap<String, Option<ConfigValue>>>,
}

impl SilverStripeServiceConfigurationLocator {
    /// A locator with an empty cache.
    pub fn new() -> SilverStripeServiceConfigurationLocator {
        SilverStripeServiceConfigurationLocator::default()
    }

    /// configFor($name): Config::inst()->get(Injector::class, $name), cached
    fn config_for(&self, name: &str) -> Option<ConfigValue> {
        if let Some(c) = self.configs.lock().unwrap().get(name) {
            return c.clone();
        }
        let config = Config::inst().get("SilverStripe\\Core\\Injector\\Injector", Some(name), Exclude::NONE);
        self.configs.lock().unwrap().insert(name.to_string(), config.clone());
        config
    }
}

impl ServiceConfigurationLocator for SilverStripeServiceConfigurationLocator {
    fn locate_config_for(&self, name: &str) -> Option<ConfigValue> {
        let config = self.config_for(name).filter(|c| !c.is_empty())?;
        // `%$Source`: inherit the named config
        if let ConfigValue::Str(s) = &config {
            if s.len() >= 2 && s[..2].eq_ignore_ascii_case("%$") {
                let source = &s[2..];
                if let Some(inherited) = self.locate_config_for(source) {
                    return Some(inherited);
                }
                // no config for the referenced service, but a real class: alias to it
                if ClassInfo::exists(source) {
                    let spec: PhpArray = [(Key::from_str_key("class"), ConfigValue::Str(source.to_string()))].into_iter().collect();
                    return Some(ConfigValue::Array(spec));
                }
                return None;
            }
        }
        Some(config)
    }

    fn clone_box(&self) -> Box<dyn ServiceConfigurationLocator> {
        Box::new(SilverStripeServiceConfigurationLocator { configs: Mutex::new(self.configs.lock().unwrap().clone()) })
    }
}
