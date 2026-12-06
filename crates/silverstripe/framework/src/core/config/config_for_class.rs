//! `SilverStripe\Core\Config\Config_ForClass` – the config of one class

use ::config::collections::config_collection_interface::Exclude;
use ::config::value::{ConfigValue, PhpArray};

use super::config::Config;

/// `SilverStripe\Core\Config\Config_ForClass`: the config of one class (`Config::forClass()`, `config()`).
#[derive(Clone, Debug)]
pub struct ConfigForClass {
    class: String,
}

impl ConfigForClass {
    /// __construct($class)
    pub fn new(class: &str) -> ConfigForClass {
        ConfigForClass { class: class.to_string() }
    }

    /// merge($name, $value)
    pub fn merge(&self, name: &str, value: PhpArray) -> &Self {
        Config::modify(|c| c.merge(&self.class, Some(name), value));
        self
    }

    /// set($name, $value)
    pub fn set(&self, name: &str, value: ConfigValue) -> &Self {
        Config::modify(|c| c.set(&self.class, Some(name), value, PhpArray::new()));
        self
    }

    /// __isset($name)
    pub fn isset(&self, name: &str) -> bool {
        self.get(name, Exclude::NONE).is_some()
    }

    /// get($name, $options = 0)
    pub fn get(&self, name: &str, options: Exclude) -> Option<ConfigValue> {
        Config::inst().get(&self.class, Some(name), options)
    }

    /// remove($name)
    pub fn remove(&self, name: &str) -> &Self {
        Config::modify(|c| c.remove(&self.class, Some(name)));
        self
    }

    /// forClass($class)
    pub fn for_class(&self, class: &str) -> ConfigForClass {
        Config::for_class(class)
    }

    /// uninherited($name)
    pub fn uninherited(&self, name: &str) -> Option<ConfigValue> {
        self.get(name, Exclude::Flags(Config::UNINHERITED))
    }

    /// get($name) as a string (`(string)`), None when not set
    pub fn get_string(&self, name: &str) -> Option<String> {
        self.get(name, Exclude::NONE).map(|v| v.to_php_string())
    }

    /// get($name) as a bool (`(bool)`), false when not set
    pub fn get_bool(&self, name: &str) -> bool {
        self.get(name, Exclude::NONE).is_some_and(|v| !v.is_empty())
    }

    /// get($name) as an int (`(int)`), None when not set
    pub fn get_int(&self, name: &str) -> Option<i64> {
        self.get(name, Exclude::NONE).map(|v| match v {
            ConfigValue::Int(i) => i,
            ConfigValue::Float(f) => f as i64,
            ConfigValue::Bool(b) => b as i64,
            v => v.to_php_string().trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
        })
    }

    /// get($name) as a list of strings (the values of the array), empty when not set
    pub fn get_strings(&self, name: &str) -> Vec<String> {
        match self.get(name, Exclude::NONE) {
            Some(ConfigValue::Array(a)) => a.iter().filter(|(_, v)| !v.is_null()).map(|(_, v)| v.to_php_string()).collect(),
            Some(v) if !v.is_empty() => vec![v.to_php_string()],
            _ => vec![],
        }
    }

    /// get($name) as key => string value pairs, in order (empty when not set)
    pub fn get_string_map(&self, name: &str) -> Vec<(String, String)> {
        match self.get(name, Exclude::NONE) {
            Some(ConfigValue::Array(a)) => a.iter().map(|(k, v)| (k.as_string(), v.to_php_string())).collect(),
            _ => vec![],
        }
    }
}
