//! `SilverStripe\Config\Transformer\PrivateStaticTransformer` – the `private static` properties of
//! every class as its base config. The reflection of the classes is given by the caller.

use regex::Regex;

use super::transformer_interface::TransformerInterface;
use crate::collections::mutable_config_collection_interface::MutableConfigCollectionInterface;
use crate::value::{ConfigValue, Key, PhpArray};

/// What ReflectionProperty gives of a static property
#[derive(Clone, Debug)]
pub struct ReflectionProperty {
    /// `ReflectionProperty::getName()`.
    pub name: String,
    /// `ReflectionProperty::isPrivate()`.
    pub is_private: bool,
    /// `ReflectionProperty::getDocComment()` (empty when there is none).
    pub doc_comment: String,
    /// getValue(): None for an object (or a value that holds one)
    pub value: Option<ConfigValue>,
}

/// What ReflectionClass gives of a class
#[derive(Clone, Debug)]
pub struct ReflectionClass {
    /// `ReflectionClass::getName()`.
    pub name: String,
    /// `ReflectionClass::getFileName()`.
    pub file_name: String,
    /// The static properties of the class (`getProperties(ReflectionProperty::IS_STATIC)`).
    pub static_properties: Vec<ReflectionProperty>,
}

/// The classes (getClasses()) and their reflection (None: class_exists() fails)
pub type ClassesFn = Box<dyn Fn() -> Vec<String>>;
/// The reflection of a class by name (`None` when the class does not exist).
pub type ReflectFn = Box<dyn Fn(&str) -> Option<ReflectionClass>>;

/// `PrivateStaticTransformer`: adds the `private static` properties of the classes to the config.
pub struct PrivateStaticTransformer {
    classes: ClassesFn,
    reflect: ReflectFn,
}

/// getClassConfig(): ['value' => …, 'metadata' => …, 'deprecated' => …]
pub struct ClassConfig {
    /// The config values by property name.
    pub value: PhpArray,
    /// The metadata of the values.
    pub metadata: PhpArray,
    /// The deprecated properties (those whose doc comment has `@deprecated`).
    pub deprecated: PhpArray,
}

impl PrivateStaticTransformer {
    /// `new PrivateStaticTransformer($classes)`, with the reflection callback.
    pub fn new(classes: ClassesFn, reflect: ReflectFn) -> PrivateStaticTransformer {
        PrivateStaticTransformer { classes, reflect }
    }

    /// getClasses()
    pub fn get_classes(&self) -> Vec<String> {
        (self.classes)()
    }

    /// getClassConfig($class)
    pub fn get_class_config(&self, reflection: &ReflectionClass) -> ClassConfig {
        let mut class_config = PhpArray::new();
        let mut deprecated = PhpArray::new();
        for prop in &reflection.static_properties {
            if !is_config_property(prop) {
                continue;
            }
            if let Some(value) = &prop.value {
                class_config.insert(Key::from_str_key(&prop.name), value.clone());
            }
            if prop.doc_comment.contains("@deprecated") {
                deprecated.insert(
                    Key::from_str_key(&prop.name),
                    ConfigValue::Array(get_deprecated_data(&prop.doc_comment, &reflection.name, &prop.name)),
                );
            }
        }
        let metadata: PhpArray = [
            (Key::from_str_key("filename"), ConfigValue::Str(reflection.file_name.clone())),
            (Key::from_str_key("class"), ConfigValue::Str(reflection.name.clone())),
            (Key::from_str_key("transformer"), ConfigValue::Str("SilverStripe\\Config\\Transformer\\PrivateStaticTransformer".into())),
        ]
        .into_iter()
        .collect();
        ClassConfig { value: class_config, metadata, deprecated }
    }
}

/// getDeprecatedData($docComment, $class, $propName)
fn get_deprecated_data(doc: &str, class: &str, prop: &str) -> PhpArray {
    let message = format!("Config {class}.{prop} is deprecated.");
    let entry = |version: &str, msg: String| -> PhpArray {
        [(Key::from_str_key("version"), ConfigValue::Str(version.into())), (Key::from_str_key("message"), ConfigValue::Str(msg))]
            .into_iter()
            .collect()
    };
    let versioned = Regex::new(r"@deprecated ([0-9.:]+) *(.*)(\n|$)").unwrap();
    if let Some(m) = versioned.captures(doc) {
        return entry(&m[1], prepare_message(&message, &m[2]));
    }
    let plain = Regex::new(r"@deprecated *(.*)(\n|$)").unwrap();
    let rest = plain.captures(doc).map(|m| m[1].to_string()).unwrap_or_default();
    entry("1.0.0", prepare_message(&message, &rest))
}

/// prepareMessage()
fn prepare_message(message: &str, m: &str) -> String {
    format!("{message} {}.", m.trim().trim_end_matches('.')).trim().to_string()
}

/// isConfigProperty(): private, and not marked `@internal` (unless also `@config`). PHP throws
/// for a non-private static that overrides a parent's private one.
fn is_config_property(prop: &ReflectionProperty) -> bool {
    if !prop.is_private {
        return false;
    }
    if prop.doc_comment.contains("@config") {
        return true;
    }
    !prop.doc_comment.contains("@internal")
}

impl TransformerInterface for PrivateStaticTransformer {
    fn transform(&mut self, collection: &mut dyn MutableConfigCollectionInterface) {
        for class in self.get_classes() {
            let Some(reflection) = (self.reflect)(&class) else { continue };
            let item = self.get_class_config(&reflection);
            collection.set(&class, None, ConfigValue::Array(item.value), item.metadata);
            if !item.deprecated.is_empty() {
                let entry: PhpArray = [(Key::from_str_key(&class.to_lowercase()), ConfigValue::Array(item.deprecated))].into_iter().collect();
                collection.merge("__deprecated", Some("config"), entry);
            }
        }
    }
}
