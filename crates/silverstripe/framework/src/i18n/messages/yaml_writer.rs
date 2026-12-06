//! SilverStripe\i18n\Messages\YamlWriter – writes `lang/{locale}.yml` with Symfony's YAML Dumper

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::symfony_yaml::Dumper;
use super::writer::Writer;
use crate::i18n::text_collection::i18n_text_collector::{ksort, parse_plurals, PLURALS};

/// `YamlWriter`: writes `lang/{locale}.yml` files using the Symfony YAML `Dumper`.
pub struct YamlWriter;

impl Writer for YamlWriter {
    fn write(&self, messages: &Map<String, Value>, locale: &str, path: &Path) -> Option<PathBuf> {
        if messages.is_empty() {
            return None;
        }
        let lang = path.join("lang");
        if !lang.exists() {
            let _ = std::fs::create_dir_all(&lang);
            let _ = std::fs::write(lang.join("_manifest_exclude"), "");
        }
        let content = self.get_yaml(messages, locale);
        let file = lang.join(format!("{locale}.yml"));
        std::fs::write(&file, content).ok()?;
        Some(file)
    }
}

impl YamlWriter {
    /// denormaliseMessages(): `class.key` => [class => [key => value]]
    pub fn denormalise_messages(&self, messages: &Map<String, Value>) -> Map<String, Value> {
        let mut sorted = messages.clone();
        ksort(&mut sorted);
        let mut entities = Map::new();
        for (entity, value) in sorted {
            let value = self.denormalise_value(&value);
            if !entity.contains('.') {
                entities.insert(entity, value);
                continue;
            }
            let (class, key) = self.get_class_key(&entity);
            let slot = entities.entry(class).or_insert_with(|| Value::Object(Map::new()));
            if !slot.is_object() {
                *slot = Value::Object(Map::new());
            }
            slot.as_object_mut().unwrap().insert(key, value);
        }
        entities
    }

    /// denormaliseValue()
    pub fn denormalise_value(&self, value: &Value) -> Value {
        let plurals = self.get_plural_form(value);
        if !plurals.is_empty() {
            return Value::Object(plurals);
        }
        let Value::Object(m) = value else { return value.clone() };
        match m.get("default") {
            Some(d) if truthy(d) => self.denormalise_value(d),
            _ => Value::Null,
        }
    }

    /// getPluralForm()
    fn get_plural_form(&self, value: &Value) -> Map<String, Value> {
        match value {
            Value::Object(m) => m.iter().filter(|(k, _)| PLURALS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect(),
            Value::String(s) => parse_plurals(s).into_iter().collect(),
            _ => Map::new(),
        }
    }

    /// getYaml()
    pub fn get_yaml(&self, messages: &Map<String, Value>, locale: &str) -> String {
        let entities = self.denormalise_messages(messages);
        let mut root = Map::new();
        root.insert(locale.to_string(), Value::Object(entities));
        Dumper::new(2).dump(&Value::Object(root), 99)
    }

    /// getClassKey(): a `.ss` suffix stays with the class
    fn get_class_key(&self, entity: &str) -> (String, String) {
        let mut parts: Vec<&str> = entity.split('.').collect();
        let mut class = parts.remove(0).to_string();
        if parts.len() > 1 && parts[0] == "ss" {
            class.push_str(".ss");
            parts.remove(0);
        }
        (class, parts.join("."))
    }
}

/// PHP truthiness of a value
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty() && s != "0",
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
