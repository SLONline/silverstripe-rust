//! `SilverStripe\Core\Config\Middleware\ExtensionMiddleware` – merges the config of the class's
//! `extensions` (and their parents, root first) and their get_extra_config()

use ::config::collections::config_collection_interface::Exclude;
use ::config::merge_strategy::priority::Priority;
use ::config::middleware::middleware::{Middleware, Next};
use ::config::middleware::middleware_common::MiddlewareCommon;
use ::config::value::{ConfigValue, Key, PhpArray};

use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;

/// `ExtensionMiddleware`: adds the config of the class's extensions.
#[derive(Clone, Debug, Default)]
pub struct ExtensionMiddleware {
    /// The disable flag and the shared middleware state.
    pub common: MiddlewareCommon,
}

impl ExtensionMiddleware {
    /// `__construct($disableFlag)`
    pub fn new(disable_flag: i64) -> ExtensionMiddleware {
        ExtensionMiddleware { common: MiddlewareCommon::new(disable_flag) }
    }

    /// getExtraConfig($class, $classConfig, $excludeMiddleware)
    pub fn get_extra_config(&self, class: &str, exclude: Exclude) -> Result<Vec<PhpArray>, String> {
        let flags = match exclude {
            Exclude::All => return Ok(vec![]),
            Exclude::Flags(f) => f,
        };
        let source = Config::class_config(class, Exclude::Flags(Config::UNINHERITED | flags | self.common.get_disable_flag()));
        let Some(ConfigValue::Array(extensions)) = source.get_str("extensions").filter(|v| !v.is_empty()) else {
            return Ok(vec![]);
        };
        let mut out = vec![];
        for (_, extension) in extensions.iter() {
            if extension.is_null() {
                continue;
            }
            let (extension_class, args) = ClassInfo::parse_class_spec(&extension.to_php_string());
            // strtok($extensionClass, '.'): strip the service name specifier
            let extension_class = extension_class.split('.').find(|s| !s.is_empty()).unwrap_or("").to_string();
            if !ClassInfo::exists(&extension_class) {
                return Err(format!("{class} references nonexistent {extension_class} in 'extensions'"));
            }
            // add_to_class() only resets the extension's per-class caches
            for (_, parent) in ClassInfo::ancestry(&extension_class) {
                let config = Config::class_config(&parent, Exclude::Flags(Config::EXCLUDE_EXTRA_SOURCES | Config::UNINHERITED));
                if !config.is_empty() {
                    out.push(config);
                }
                if let Some(extra) = extra_config_of(&parent, class, &args) {
                    if !extra.is_empty() {
                        out.push(extra);
                    }
                }
            }
        }
        Ok(out)
    }
}

/// The extensions that declare get_extra_config() themselves (ClassInfo::has_method_from())
pub(crate) fn extra_config_of(extension: &str, class: &str, args: &[serde_json::Value]) -> Option<PhpArray> {
    let arr = |pairs: Vec<(&str, ConfigValue)>| -> PhpArray { pairs.into_iter().map(|(k, v)| (Key::from_str_key(k), v)).collect() };
    match extension.to_lowercase().as_str() {
        // Hierarchy::get_extra_config(): ['has_one' => ['Parent' => $class]]
        "silverstripe\\orm\\hierarchy\\hierarchy" => Some(arr(vec![(
            "has_one",
            ConfigValue::Array(arr(vec![("Parent", ConfigValue::Str(class.to_string()))])),
        )])),
        // FulltextSearchable::get_extra_config(): the SearchFields fulltext index over $args
        "silverstripe\\orm\\search\\fulltextsearchable" => {
            let columns: PhpArray = args.iter().enumerate().map(|(i, a)| (Key::Int(i as i64), json_to_config(a))).collect();
            Some(arr(vec![(
                "indexes",
                ConfigValue::Array(arr(vec![(
                    "SearchFields",
                    ConfigValue::Array(arr(vec![
                        ("type", ConfigValue::Str("fulltext".into())),
                        ("name", ConfigValue::Str("SearchFields".into())),
                        ("columns", ConfigValue::Array(columns)),
                    ])),
                )])),
            )]))
        }
        _ => None,
    }
}

/// A class spec argument as a config value
fn json_to_config(v: &serde_json::Value) -> ConfigValue {
    match v {
        serde_json::Value::Null => ConfigValue::Null,
        serde_json::Value::Bool(b) => ConfigValue::Bool(*b),
        serde_json::Value::Number(n) => n.as_i64().map(ConfigValue::Int).unwrap_or_else(|| ConfigValue::Float(n.as_f64().unwrap_or(0.0))),
        serde_json::Value::String(s) => ConfigValue::Str(s.clone()),
        serde_json::Value::Array(a) => ConfigValue::Array(a.iter().enumerate().map(|(i, v)| (Key::Int(i as i64), json_to_config(v))).collect()),
        serde_json::Value::Object(o) => ConfigValue::Array(o.iter().map(|(k, v)| (Key::from_str_key(k), json_to_config(v))).collect()),
    }
}

impl Middleware for ExtensionMiddleware {
    fn get_class_config(&self, class: &str, exclude: Exclude, next: Next) -> PhpArray {
        let mut config = next(class, exclude);
        if !self.common.enabled(exclude) {
            return config;
        }
        // PHP throws InvalidArgumentException for an unknown extension class
        for extra in self.get_extra_config(class, exclude).unwrap_or_else(|e| panic!("{e}")) {
            config = Priority::merge_array(config, extra);
        }
        config
    }

    fn clone_box(&self) -> Box<dyn Middleware> {
        Box::new(self.clone())
    }
}
