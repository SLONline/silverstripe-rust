//! SilverStripe\i18n\Messages\YamlReader – a `lang/{locale}.yml` file normalised to `class.key`

use std::path::Path;

use serde_json::{Map, Value};

use super::reader::Reader;
use crate::i18n::text_collection::i18n_text_collector::ksort;
use crate::i18n::text_collection::source_config::yaml_node;

/// `YamlReader`: reads `lang/{locale}.yml` files and flattens them to `class.key` entries.
pub struct YamlReader;

impl Reader for YamlReader {
    fn read(&self, locale: &str, path: &Path) -> Map<String, Value> {
        let Ok(src) = std::fs::read_to_string(path) else { return Map::new() };
        let Ok(docs) = yaml_rust2::YamlLoader::load_from_str(&src) else { return Map::new() };
        let Some(Value::Object(root)) = docs.first().map(yaml_node) else { return Map::new() };
        match root.get(locale) {
            Some(Value::Object(entities)) if !entities.is_empty() => YamlReader::normalise_messages(entities),
            _ => Map::new(),
        }
    }
}

impl YamlReader {
    /// normaliseMessages(): squash the class and key levels together
    pub fn normalise_messages(entities: &Map<String, Value>) -> Map<String, Value> {
        let mut messages = Map::new();
        for (class, keys) in entities {
            match keys {
                Value::Object(keys) => {
                    for (key, value) in keys {
                        messages.insert(format!("{class}.{key}"), value.clone());
                    }
                }
                other => {
                    messages.insert(class.clone(), other.clone());
                }
            }
        }
        ksort(&mut messages);
        messages
    }
}
