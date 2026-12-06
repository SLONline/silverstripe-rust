//! SilverStripe\ORM\FieldType\DBLocale (template methods) – a Varchar(16) locale code whose
//! names come from ICU (Locale::getDisplayLanguage via IntlLocales).

use std::rc::Rc;

use crate::view::dbfield::{nl2br, raw2xml, string_method, StrKind};
use crate::intl_locale::Locale;
use crate::view::i18n::lang_from_locale;
use crate::view::locale_data::{LANGUAGE_CODES, LANGUAGE_NATIVE};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `DBLocale` as a template value.
#[derive(Clone, Debug)]
pub struct DBLocale {
    /// the locale code, e.g. `en_US` (None for null)
    pub value: Option<Rc<str>>,
}

impl DBLocale {
    /// A DBLocale of `value`.
    pub fn new(value: Option<&str>) -> Self {
        DBLocale { value: value.map(Rc::from) }
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    fn raw(&self) -> &str {
        self.value.as_deref().unwrap_or("")
    }

    fn lang_index(&self) -> Option<usize> {
        let lang = lang_from_locale(self.raw()).to_ascii_lowercase();
        LANGUAGE_CODES.iter().position(|c| *c == lang)
    }

    /// Nice()
    pub fn nice(&self, show_native: bool, r: &Renderer) -> String {
        if show_native { self.get_native_name() } else { self.get_short_name(r) }
    }

    /// RFC1766() – i18n::convert_rfc1766()
    pub fn rfc1766(&self) -> String {
        self.raw().replace('_', "-")
    }

    /// getShortName() – IntlLocales::languageName() in the current locale
    pub fn get_short_name(&self, r: &Renderer) -> String {
        Locale::get_display_language(self.raw(), r.engine.locale()).unwrap_or_default()
    }

    /// getLongName() – IntlLocales::localeName() in the current locale
    pub fn get_long_name(&self, r: &Renderer) -> String {
        Locale::get_display_name(self.raw(), r.engine.locale()).unwrap_or_default()
    }

    /// getNativeName() – the language name in its own locale
    pub fn get_native_name(&self) -> String {
        match self.lang_index() {
            Some(i) => LANGUAGE_NATIVE[i].to_string(),
            None => lang_from_locale(self.raw()).to_ascii_lowercase(),
        }
    }
}

impl ViewData for DBLocale {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "nice" => Some(Value::text(self.nice(args.first().is_some_and(|a| a.truthy()), r))),
            "rfc1766" => Some(Value::text(self.rfc1766())),
            "shortname" | "getshortname" => Some(Value::text(self.get_short_name(r))),
            "longname" | "getlongname" => Some(Value::text(self.get_long_name(r))),
            "nativename" | "getnativename" => Some(Value::text(self.get_native_name())),
            "exists" => Some(Value::Bool(!self.raw().is_empty())),
            _ => string_method(StrKind::Varchar, self.raw(), name, args, r),
        }
    }
    /// DBString::forTemplate()
    fn for_template(&self, _r: &Renderer) -> String {
        nl2br(&raw2xml(self.raw()))
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.raw().to_string())
    }
    fn exists(&self) -> bool {
        !self.raw().is_empty()
    }
}
