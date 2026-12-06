//! SilverStripe\i18n\Messages\Symfony\SymfonyMessageProvider – i18n::_t() through the Symfony
//! translator (view/i18n.rs Translator: catalogues of the locale, its language and the `en` fallback)

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use crate::i18n::i18n::I18n;
use crate::i18n::messages::message_provider::MessageProvider;
use crate::view::i18n::Translator;

/// `SymfonyMessageProvider`: the default `MessageProvider`, backed by a per-locale `Translator`.
#[derive(Default)]
pub struct SymfonyMessageProvider {
    /// `$loadedLocales`: the translator of each loaded locale (Translator::addResource() of the
    /// locale and its language)
    loaded_locales: RefCell<HashMap<String, Rc<Translator>>>,
    source_dirs: RefCell<Vec<PathBuf>>,
}

impl SymfonyMessageProvider {
    /// getTranslator() of a locale
    pub fn get_translator(&self, locale: &str) -> Rc<Translator> {
        self.load(locale);
        self.loaded_locales.borrow()[locale].clone()
    }

    /// setTranslator($translator): a translator loaded elsewhere for its locale
    pub fn set_translator(&self, translator: Rc<Translator>) -> &Self {
        if self.source_dirs.borrow().is_empty() {
            *self.source_dirs.borrow_mut() = translator.dirs.clone();
        }
        self.loaded_locales.borrow_mut().insert(translator.locale.clone(), translator);
        self
    }

    /// load($locale)
    fn load(&self, locale: &str) {
        if self.loaded_locales.borrow().contains_key(locale) {
            return;
        }
        let translator = Translator::load(locale, &self.get_source_dirs());
        self.loaded_locales.borrow_mut().insert(locale.to_string(), Rc::new(translator));
    }

    /// getSourceDirs(): i18n::getSources()->getLangDirs() by default (module dirs with a `lang` dir)
    pub fn get_source_dirs(&self) -> Vec<PathBuf> {
        if self.source_dirs.borrow().is_empty() {
            *self.source_dirs.borrow_mut() = crate::view::i18n::lang_dirs(&crate::default_base_path(), &[]);
        }
        self.source_dirs.borrow().clone()
    }

    /// setSourceDirs($sourceDirs)
    pub fn set_source_dirs(&self, source_dirs: Vec<PathBuf>) -> &Self {
        *self.source_dirs.borrow_mut() = source_dirs;
        self.loaded_locales.borrow_mut().clear();
        self
    }

    /// templateInjection($injection): `{name}` placeholders
    pub fn template_injection(injection: &[(&str, String)]) -> Vec<(String, String)> {
        injection.iter().map(|(k, v)| (format!("{{{k}}}"), v.clone())).collect()
    }

    /// normalisePlurals($parts)
    pub fn normalise_plurals(parts: &[&str]) -> String {
        parts.join("|")
    }

    fn trans_with_default(&self, entity: &str, default: &str, arguments: &[(String, String)]) -> String {
        let translator = self.get_translator(&I18n::get_locale());
        let result = translator.trans(entity, arguments);
        // manually inject default if no translation found
        if result == entity {
            return translator.trans(default, arguments);
        }
        result
    }
}

impl MessageProvider for SymfonyMessageProvider {
    fn translate(&self, entity: &str, default: &str, injection: &[(&str, String)]) -> String {
        let arguments = Self::template_injection(injection);
        self.trans_with_default(entity, default, &arguments)
    }

    fn pluralise(&self, entity: &str, default: &str, injection: &[(&str, String)], count: &str) -> String {
        let mut arguments = Self::template_injection(injection);
        arguments.retain(|(k, _)| k != "%count%");
        arguments.push(("%count%".into(), count.to_string()));
        self.trans_with_default(entity, default, &arguments)
    }
}
