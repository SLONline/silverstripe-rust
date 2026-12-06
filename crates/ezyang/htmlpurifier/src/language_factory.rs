//! `HTMLPurifier_LanguageFactory`: class responsible for generating HTMLPurifier_Language objects,
//! managing caching and fallbacks.
//!
//! Note: Thanks to MediaWiki for the general logic, although this version has been entirely rewritten
//! Todo: Serialized cache for languages
//!
//! Only the English message file ships with the library, so every other code falls back to it.

use std::cell::RefCell;
use std::rc::Rc;

use crate::attr_def::lang::Lang;
use crate::attr_def::AttrDef;
use crate::config::Config;
use crate::context::Context;
use crate::language::Language;
use crate::php::{Key, PArray};

/// the cached keys of one language (`$fallback`, `$messages`, `$errorNames`)
#[derive(Clone, Default)]
pub struct LanguageCache {
    /// fallback language code
    pub fallback: Option<String>,
    /// messages
    pub messages: PArray<String>,
    /// error names
    pub error_names: PArray<String>,
}

/// `HTMLPurifier_LanguageFactory`
#[derive(Default)]
pub struct LanguageFactory {
    /// Cache of language code information used to load HTMLPurifier_Language objects.
    cache: RefCell<PArray<LanguageCache>>,
}

thread_local! {
    static INSTANCE: Rc<LanguageFactory> = Rc::new(LanguageFactory::default());
}

/// `Language/messages/en.php`
fn en_messages() -> LanguageCache {
    let messages = [
        ("HTMLPurifier", "HTML Purifier"),
        // for unit testing purposes
        ("LanguageFactoryTest: Pizza", "Pizza"),
        ("LanguageTest: List", "$1"),
        ("LanguageTest: Hash", "$1.Keys; $1.Values"),
        ("Item separator", ", "),
        ("Item separator last", " and "), // non-Harvard style
        ("ErrorCollector: No errors", "No errors detected. However, because error reporting is still incomplete, there may have been errors that the error collector was not notified of; please inspect the output HTML carefully."),
        ("ErrorCollector: At line", " at line $line"),
        ("ErrorCollector: Incidental errors", "Incidental errors"),
        ("Lexer: Unclosed comment", "Unclosed comment"),
        ("Lexer: Unescaped lt", "Unescaped less-than sign (<) should be &lt;"),
        ("Lexer: Missing gt", "Missing greater-than sign (>), previous less-than sign (<) should be escaped"),
        ("Lexer: Missing attribute key", "Attribute declaration has no key"),
        ("Lexer: Missing end quote", "Attribute declaration has no end quote"),
        ("Lexer: Extracted body", "Removed document metadata tags"),
        ("Strategy_RemoveForeignElements: Tag transform", "<$1> element transformed into $CurrentToken.Serialized"),
        ("Strategy_RemoveForeignElements: Missing required attribute", "$CurrentToken.Compact element missing required attribute $1"),
        ("Strategy_RemoveForeignElements: Foreign element to text", "Unrecognized $CurrentToken.Serialized tag converted to text"),
        ("Strategy_RemoveForeignElements: Foreign element removed", "Unrecognized $CurrentToken.Serialized tag removed"),
        ("Strategy_RemoveForeignElements: Comment removed", "Comment containing \"$CurrentToken.Data\" removed"),
        ("Strategy_RemoveForeignElements: Foreign meta element removed", "Unrecognized $CurrentToken.Serialized meta tag and all descendants removed"),
        ("Strategy_RemoveForeignElements: Token removed to end", "Tags and text starting from $1 element where removed to end"),
        ("Strategy_RemoveForeignElements: Trailing hyphen in comment removed", "Trailing hyphen(s) in comment removed"),
        ("Strategy_RemoveForeignElements: Hyphens in comment collapsed", "Double hyphens in comments are not allowed, and were collapsed into single hyphens"),
        ("Strategy_MakeWellFormed: Unnecessary end tag removed", "Unnecessary $CurrentToken.Serialized tag removed"),
        ("Strategy_MakeWellFormed: Unnecessary end tag to text", "Unnecessary $CurrentToken.Serialized tag converted to text"),
        ("Strategy_MakeWellFormed: Tag auto closed", "$1.Compact started on line $1.Line auto-closed by $CurrentToken.Compact"),
        ("Strategy_MakeWellFormed: Tag carryover", "$1.Compact started on line $1.Line auto-continued into $CurrentToken.Compact"),
        ("Strategy_MakeWellFormed: Stray end tag removed", "Stray $CurrentToken.Serialized tag removed"),
        ("Strategy_MakeWellFormed: Stray end tag to text", "Stray $CurrentToken.Serialized tag converted to text"),
        ("Strategy_MakeWellFormed: Tag closed by element end", "$1.Compact tag started on line $1.Line closed by end of $CurrentToken.Serialized"),
        ("Strategy_MakeWellFormed: Tag closed by document end", "$1.Compact tag started on line $1.Line closed by end of document"),
        ("Strategy_FixNesting: Node removed", "$CurrentToken.Compact node removed"),
        ("Strategy_FixNesting: Node excluded", "$CurrentToken.Compact node removed due to descendant exclusion by ancestor element"),
        ("Strategy_FixNesting: Node reorganized", "Contents of $CurrentToken.Compact node reorganized to enforce its content model"),
        ("Strategy_FixNesting: Node contents removed", "Contents of $CurrentToken.Compact node removed"),
        ("AttrValidator: Attributes transformed", "Attributes on $CurrentToken.Compact transformed from $1.Keys to $2.Keys"),
        ("AttrValidator: Attribute removed", "$CurrentAttr.Name attribute on $CurrentToken.Compact removed"),
    ];
    let mut error_names = PArray::new();
    error_names.set(Key::I(1), "Error".to_string());
    error_names.set(Key::I(2), "Warning".to_string());
    error_names.set(Key::I(8), "Notice".to_string());
    LanguageCache {
        fallback: None,
        messages: PArray::from_pairs(messages.iter().map(|(k, v)| (*k, v.to_string()))),
        error_names,
    }
}

impl LanguageFactory {
    /// Retrieve sole instance of the factory.
    pub fn instance() -> Rc<LanguageFactory> {
        INSTANCE.with(|i| i.clone())
    }

    /// Creates a language object, handles class fallbacks
    pub fn create(&self, config: &Config, context: &Context, code: Option<&str>) -> Language {
        let validator = Lang::new();
        // validate language code
        let code = match code {
            None => validator.validate(&config.get_str("Core.Language"), config, context),
            Some(c) => validator.validate(c, config, context),
        };
        let code = code.unwrap_or_else(|| "en".to_string()); // malformed code becomes English

        let mut lang = if code == "en" {
            Language::new()
        } else {
            // there are no language classes: fall back
            let raw_fallback = self.get_fallback_for(&code);
            let fallback = raw_fallback.clone().unwrap_or_else(|| "en".to_string());
            let mut lang = self.create(config, context, Some(&fallback));
            if raw_fallback.is_none() {
                lang.error = true;
            }
            lang
        };
        lang.code = code;
        lang
    }

    /// Returns the fallback language for language
    ///
    /// Note: Loads the original language into cache
    pub fn get_fallback_for(&self, code: &str) -> Option<String> {
        self.load_language(code).fallback
    }

    /// Loads language into the cache, handles message file and fallbacks
    pub fn load_language(&self, code: &str) -> LanguageCache {
        if let Some(c) = self.cache.borrow().get_s(code) {
            return c.clone();
        }
        // only en.php exists: any other code has an empty cache merged with the English fallback
        let cache = en_messages();
        self.cache.borrow_mut().set(Key::from_str(code), cache.clone());
        cache
    }
}
