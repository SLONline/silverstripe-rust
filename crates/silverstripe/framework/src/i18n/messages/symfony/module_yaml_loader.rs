//! SilverStripe\i18n\Messages\Symfony\ModuleYamlLoader – the message catalogue of a locale from the
//! `{locale}.yml` files of all lang dirs (the first dir wins), messages normalised to strings

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

use crate::i18n::messages::reader::Reader;
use crate::i18n::messages::yaml_reader::YamlReader;

/// `ModuleYamlLoader`: loads a locale's message catalogue from the `{locale}.yml` files of the lang dirs.
pub struct ModuleYamlLoader {
    reader: Box<dyn Reader>,
}

impl Default for ModuleYamlLoader {
    fn default() -> Self {
        ModuleYamlLoader { reader: Box::new(YamlReader) }
    }
}

/// (string) cast of a YAML scalar
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(if *b { "1".into() } else { String::new() }),
        Value::Number(n) => Some(match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        }),
        _ => None,
    }
}

impl ModuleYamlLoader {
    /// load($resource, $locale): `resource` are the lang dirs; ksort()ed messages
    pub fn load(&self, resource: &[PathBuf], locale: &str) -> BTreeMap<String, String> {
        let mut messages: BTreeMap<String, String> = BTreeMap::new();
        for path in resource {
            for (k, v) in self.load_messages(path, locale) {
                // already-loaded messages have higher priority
                if let Some(v) = v {
                    messages.entry(k).or_insert(v);
                }
            }
        }
        messages
    }

    /// `getReader()`: the reader used to parse the YAML files (`YamlReader` by default).
    pub fn get_reader(&self) -> &dyn Reader {
        self.reader.as_ref()
    }

    /// `setReader($reader)`: replaces the reader; returns `self` for chaining.
    pub fn set_reader(&mut self, reader: Box<dyn Reader>) -> &mut Self {
        self.reader = reader;
        self
    }

    /// loadMessages($path, $locale): `$path . $locale . '.yml'`
    fn load_messages(&self, path: &std::path::Path, locale: &str) -> Vec<(String, Option<String>)> {
        let file_path = path.join(format!("{locale}.yml"));
        let messages = self.get_reader().read(locale, &file_path);
        Self::normalise_messages(&messages, locale)
    }

    /// normaliseMessages($messages, $locale)
    fn normalise_messages(messages: &serde_json::Map<String, Value>, locale: &str) -> Vec<(String, Option<String>)> {
        messages.iter().map(|(k, v)| (k.clone(), Self::normalise_message(k, v, locale))).collect()
    }

    /// normaliseMessage($key, $value, $locale): `default` key, else the plurals encoded as `a|b`
    fn normalise_message(key: &str, value: &Value, locale: &str) -> Option<String> {
        let Value::Object(value) = value else { return scalar(value) };
        if let Some(d) = value.get("default").filter(|d| !d.is_null()) {
            return scalar(d);
        }
        let plurals: Vec<(String, String)> = value.iter().filter_map(|(k, v)| scalar(v).map(|v| (k.clone(), v))).collect();
        if let Some(p) = crate::i18n::i18n::I18n::encode_plurals(&plurals) {
            return Some(p);
        }
        // trigger_error(): mismatched plural forms
        eprintln!("Warning: Localisation entity {locale}.{key} is invalid");
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_framework_catalogue() {
        let base = crate::default_base_path();
        let dir = base.join("vendor/silverstripe/framework/lang");
        if !dir.is_dir() {
            return;
        }
        let messages = ModuleYamlLoader::default().load(&[dir], "en");
        assert_eq!(messages.get("SilverStripe\\Security\\Security.LOGIN").map(String::as_str), Some("Log in"));
        let keys: Vec<&String> = messages.keys().collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
    }
}
