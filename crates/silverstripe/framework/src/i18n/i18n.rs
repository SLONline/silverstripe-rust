//! SilverStripe\i18n\i18n – the current locale and i18n::_t()

use std::cell::RefCell;
use std::rc::Rc;

use ::config::value::ConfigValue;

use super::messages::message_provider::MessageProvider;
use super::messages::symfony::symfony_message_provider::SymfonyMessageProvider;

/// PHP class name `SilverStripe\i18n\i18n`, the config key of this class.
pub const CLASS: &str = "SilverStripe\\i18n\\i18n";

thread_local! {
    /// `i18n::$current_locale`
    static CURRENT_LOCALE: RefCell<String> = const { RefCell::new(String::new()) };
    /// Injector::inst()->get(MessageProvider::class)
    static MESSAGE_PROVIDER: RefCell<Option<Rc<dyn MessageProvider>>> = const { RefCell::new(None) };
}

fn uninherited(name: &str) -> Option<ConfigValue> {
    crate::core::config::config::Config::for_class(CLASS).uninherited(name)
}

fn string_list(name: &str, default: &[&str]) -> Vec<String> {
    match uninherited(name) {
        Some(ConfigValue::Array(a)) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
        _ => default.iter().map(|s| s.to_string()).collect(),
    }
}

/// `SilverStripe\i18n\i18n`: static helpers for the current locale and translation (`_t()`).
pub struct I18n;

impl I18n {
    /// _t($entity, $default, $injection): `default` None when not given; Err for a non associative
    /// injection is not possible here (named pairs)
    pub fn t(entity: &str, default: Option<&str>, injection: &[(&str, String)]) -> String {
        let default = default.unwrap_or("");
        // encourage the provision of default values so that text collector can discover new strings
        if default.is_empty() && uninherited("missing_default_warning").is_none_or(|v| !v.is_empty()) {
            eprintln!("Warning: Missing default for localisation key {entity}");
        }
        // detect plurals: a {count} argument as well as a `|` pipe delimited string (if provided)
        let count = injection.iter().find(|(k, _)| *k == "count").map(|(_, v)| v.clone());
        let mut is_plural = count.is_some();
        if is_plural && !default.is_empty() && default != "0" && Self::parse_plurals(default).is_empty() {
            is_plural = false;
        }
        let provider = Self::get_message_provider();
        if is_plural {
            provider.pluralise(entity, default, injection, &count.unwrap_or_default())
        } else {
            provider.translate(entity, default, injection)
        }
    }

    /// parse_plurals($string): plural form => string for the `default_plurals` (one, other)
    pub fn parse_plurals(string: &str) -> Vec<(String, String)> {
        if string.contains('|') && string.contains("{count}") {
            let keys = string_list("default_plurals", &["one", "other"]);
            let values: Vec<&str> = string.split('|').collect();
            if keys.len() == values.len() {
                return keys.into_iter().zip(values.into_iter().map(str::to_string)).collect();
            }
        }
        vec![]
    }

    /// encode_plurals($plurals): the known plural forms (`plurals` config) joined with `|`
    pub fn encode_plurals(plurals: &[(String, String)]) -> Option<String> {
        let forms = string_list("plurals", &["zero", "one", "two", "few", "many", "other"]);
        let intersect: Vec<&str> = plurals.iter().filter(|(k, _)| forms.contains(k)).map(|(_, v)| v.as_str()).collect();
        if intersect.is_empty() {
            return None;
        }
        Some(intersect.join("|"))
    }

    /// get_closest_translation($locale): the locale or the main locale of its language when there are
    /// translations for it (Sources::getKnownLocales())
    pub fn get_closest_translation(locale: &str) -> Option<String> {
        let dirs = SymfonyMessageProvider::default().get_source_dirs();
        let pool: Vec<String> = crate::view::intl_locales::known_locales(&dirs).into_iter().map(|(k, _)| k).collect();
        if pool.iter().any(|l| l == locale) {
            return Some(locale.to_string());
        }
        let lang = crate::view::intl_locales::lang_from_locale(locale);
        let candidate = crate::view::intl_locales::locale_from_lang(&lang);
        pool.contains(&candidate).then_some(candidate)
    }

    /// convert_rfc1766($locale)
    pub fn convert_rfc1766(locale: &str) -> String {
        locale.replace('_', "-")
    }

    /// set_locale($locale): an empty locale is ignored
    pub fn set_locale(locale: &str) {
        if !locale.is_empty() && locale != "0" {
            CURRENT_LOCALE.with(|l| *l.borrow_mut() = locale.to_string());
        }
    }

    /// with_locale($locale, $callback)
    pub fn with_locale<R>(locale: &str, callback: impl FnOnce() -> R) -> R {
        let old = CURRENT_LOCALE.with(|l| l.borrow().clone());
        Self::set_locale(locale);
        struct Restore(String);
        impl Drop for Restore {
            fn drop(&mut self) {
                I18n::set_locale(&self.0);
            }
        }
        let _restore = Restore(old);
        callback()
    }

    /// `i18n::config()->get('default_locale')`
    pub fn default_locale() -> String {
        uninherited("default_locale").map(|v| v.to_php_string()).unwrap_or_else(|| "en_US".into())
    }

    /// get_locale(): the `default_locale` config until one is set
    pub fn get_locale() -> String {
        CURRENT_LOCALE.with(|l| {
            let mut l = l.borrow_mut();
            if l.is_empty() {
                *l = uninherited("default_locale").map(|v| v.to_php_string()).unwrap_or_else(|| "en_US".into());
            }
            l.clone()
        })
    }

    /// get_script_direction($locale = null)
    pub fn get_script_direction(locale: Option<&str>) -> &'static str {
        let locale = locale.map(str::to_string).unwrap_or_else(Self::get_locale);
        crate::view::intl_locales::script_direction(&locale)
    }

    /// get_template_global_variables()
    pub fn get_template_global_variables() -> Vec<(&'static str, &'static str)> {
        vec![("i18nLocale", "get_locale"), ("get_locale", "get_locale"), ("i18nScriptDirection", "get_script_direction")]
    }

    /// getMessageProvider(): the Injector's MessageProvider (SymfonyMessageProvider)
    pub fn get_message_provider() -> Rc<dyn MessageProvider> {
        MESSAGE_PROVIDER.with(|p| p.borrow_mut().get_or_insert_with(|| Rc::new(SymfonyMessageProvider::default())).clone())
    }

    /// Injector::inst()->registerService($provider, MessageProvider::class)
    pub fn set_message_provider(provider: Rc<dyn MessageProvider>) {
        MESSAGE_PROVIDER.with(|p| *p.borrow_mut() = Some(provider));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_and_plurals() {
        assert_eq!(I18n::convert_rfc1766("en_US"), "en-US");
        let parsed = I18n::parse_plurals("one {count}|{count} many");
        assert_eq!(parsed, vec![("one".to_string(), "one {count}".to_string()), ("other".to_string(), "{count} many".to_string())]);
        assert!(I18n::parse_plurals("no count|here").is_empty());
        let encoded = I18n::encode_plurals(&[("one".into(), "a".into()), ("bogus".into(), "x".into()), ("other".into(), "b".into())]);
        assert_eq!(encoded.as_deref(), Some("a|b"));
        I18n::with_locale("de_DE", || assert_eq!(I18n::get_locale(), "de_DE"));
        let base = crate::default_base_path();
        if base.join("vendor/silverstripe/framework/lang").is_dir() {
            I18n::set_locale("en_US");
            assert_eq!(I18n::t("SilverStripe\\Security\\Security.LOGIN", Some("x"), &[]), "Log in");
            assert_eq!(I18n::t("Nope.KEY", Some("{count} item|{count} items"), &[("count", "2".into())]), "2 items");
            assert_eq!(I18n::t("Nope.KEY", Some("Hi {name}"), &[("name", "Bob".into())]), "Hi Bob");
            I18n::set_locale("de_DE");
            assert_eq!(I18n::t("SilverStripe\\Security\\Security.LOGIN", Some("x"), &[]), "Einloggen");
            assert_eq!(I18n::get_closest_translation("de_AT").as_deref(), Some("de_DE"));
            assert_eq!(I18n::get_script_direction(Some("ar_SA")), "rtl");
        }
    }
}
