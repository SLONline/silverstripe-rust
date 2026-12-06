//! `HTMLPurifier_Language`: represents a language and defines localizable string formatting and other
//! functions, as well as the localized messages for HTML Purifier.

use crate::context::Context;
use crate::language_factory::LanguageFactory;
use crate::php::{self, Key, PArray};
use crate::token::TokenRef;

/// An argument substituted into a message by [`Language::format_message`]
#[derive(Clone)]
pub enum MessageArg {
    /// a token: `$n.Name`, `$n.Data`, `$n.Compact`, `$n.Serialized`, `$n.Line`
    Token(TokenRef),
    /// an array: a list gives `$n`, a hash `$n.Keys` and `$n.Values`
    Arr(PArray<String>),
    /// a scalar
    Str(String),
}

/// `HTMLPurifier_Language`
#[derive(Clone)]
pub struct Language {
    /// ISO 639 language code of language. Prefers shortest possible version
    pub code: String,
    /// Fallback language code
    pub fallback: Option<String>,
    /// Array of localizable messages
    pub messages: PArray<String>,
    /// Array of localizable error codes
    pub error_names: PArray<String>,
    /// True if no message file was found for this language, so English is being used instead. Check
    /// this if you'd like to notify the user that they've used a non-supported language.
    pub error: bool,
    /// Has the language object been loaded yet?
    pub loaded: bool,
}

impl Language {
    /// `new HTMLPurifier_Language($config, $context)`
    pub fn new() -> Self {
        Language { code: "en".into(), fallback: None, messages: PArray::new(), error_names: PArray::new(), error: false, loaded: false }
    }

    /// Loads language object with necessary info from factory cache
    ///
    /// Note: This is a lazy loader
    pub fn load(&mut self) {
        if self.loaded {
            return;
        }
        let cache = LanguageFactory::instance().load_language(&self.code);
        self.fallback = cache.fallback.clone();
        self.messages = cache.messages.clone();
        self.error_names = cache.error_names.clone();
        self.loaded = true;
    }

    fn ensure_loaded(&self) -> std::borrow::Cow<'_, Language> {
        if self.loaded {
            std::borrow::Cow::Borrowed(self)
        } else {
            let mut l = self.clone();
            l.load();
            std::borrow::Cow::Owned(l)
        }
    }

    /// Retrieves a localised message.
    pub fn get_message(&self, key: &str) -> String {
        let l = self.ensure_loaded();
        match l.messages.get_s(key) {
            Some(m) => m.clone(),
            None => format!("[{key}]"),
        }
    }

    /// Retrieves a localised error name.
    pub fn get_error_name(&self, int: i64) -> String {
        let l = self.ensure_loaded();
        match l.error_names.get(&Key::I(int)) {
            Some(m) => m.clone(),
            None => format!("[Error: {int}]"),
        }
    }

    /// Converts an array list into a string readable representation
    pub fn listify(&self, array: &[String]) -> String {
        let sep = self.get_message("Item separator");
        let sep_last = self.get_message("Item separator last");
        let mut ret = String::new();
        let c = array.len();
        for (i, item) in array.iter().enumerate() {
            if i == 0 {
            } else if i + 1 < c {
                ret.push_str(&sep);
            } else {
                ret.push_str(&sep_last);
            }
            ret.push_str(item);
        }
        ret
    }

    /// Formats a localised message with passed parameters
    ///
    /// Todo: Implement conditionals? Right now, some messages make reference to line numbers, but those
    /// aren't always available
    pub fn format_message(&self, key: &str, args: &PArray<MessageArg>, context: &Context) -> String {
        let l = self.ensure_loaded();
        let Some(raw) = l.messages.get_s(key) else {
            return format!("[{key}]");
        };
        let mut subst: PArray<String> = PArray::new();
        for (i, value) in args.iter() {
            let i = i.as_string();
            match value {
                MessageArg::Token(t) => {
                    let generator = context.generator.get();
                    let t = t.borrow();
                    // factor this out some time
                    if t.is_tag_class() {
                        subst.set(Key::S(format!("${i}.Name")), t.name.clone());
                    }
                    if t.is_text() || t.is_comment() {
                        subst.set(Key::S(format!("${i}.Data")), t.data.clone());
                    }
                    let serialized = generator.generate_from_token(&t);
                    subst.set(Key::S(format!("${i}.Compact")), serialized.clone());
                    subst.set(Key::S(format!("${i}.Serialized")), serialized);
                    // a more complex algorithm for compact representation could be introduced for all
                    // types of tokens. This may need to be factored out into a dedicated class
                    if !t.attr.is_empty() {
                        let mut stripped = t.clone();
                        stripped.attr = PArray::new();
                        subst.set(Key::S(format!("${i}.Compact")), generator.generate_from_token(&stripped));
                    }
                    let line = match t.line {
                        Some(l) if l != 0 => l.to_string(),
                        _ => "unknown".to_string(),
                    };
                    subst.set(Key::S(format!("${i}.Line")), line);
                }
                MessageArg::Arr(a) => {
                    let keys: Vec<&Key> = a.keys().collect();
                    let is_list = keys.iter().enumerate().all(|(n, k)| **k == Key::I(n as i64));
                    if is_list {
                        let vals: Vec<String> = a.values().cloned().collect();
                        subst.set(Key::S(format!("${i}")), self.listify(&vals));
                    } else {
                        let ks: Vec<String> = keys.iter().map(|k| k.as_string()).collect();
                        let vals: Vec<String> = a.values().cloned().collect();
                        subst.set(Key::S(format!("${i}.Keys")), self.listify(&ks));
                        subst.set(Key::S(format!("${i}.Values")), self.listify(&vals));
                    }
                }
                MessageArg::Str(s) => subst.set(Key::S(format!("${i}")), s.clone()),
            }
        }
        let pairs: Vec<(String, String)> = subst.iter().map(|(k, v)| (k.as_string(), v.clone())).collect();
        let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        php::strtr(raw, &pairs)
    }
}

impl Default for Language {
    fn default() -> Self {
        Self::new()
    }
}
