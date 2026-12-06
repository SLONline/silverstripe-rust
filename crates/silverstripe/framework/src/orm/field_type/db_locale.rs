//! `SilverStripe\ORM\FieldType\DBLocale` – a DBVarchar(16) locale code named through
//! IntlLocales (`i18n::getData()`): ICU display names of the generated locale data.

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{DBStringTrait, DB_STRING};
use super::db_varchar::{self, db_varchar_forward, DBVarchar, DBVarcharTrait, DB_VARCHAR};
use crate::i18n::i18n::I18n;
use crate::php_serialize::PhpValue;
use crate::intl_locale::Locale;

/// DBLocale::class
pub const DB_LOCALE: &str = "SilverStripe\\ORM\\FieldType\\DBLocale";

/// `SilverStripe\ORM\FieldType\DBLocale`: a locale code.
#[derive(Clone, Debug)]
pub struct DBLocale {
    /// The DBVarchar properties (the PHP parent class).
    pub varchar: DBVarchar,
}

impl DBLocale {
    /// __construct($name = null, $size = 16)
    pub fn new(name: Option<&str>, size: i64) -> DBLocale {
        let mut f = DBLocale { varchar: DBVarchar::alloc(name, size) };
        f.init(super::db_string::construct_options(vec![]));
        f
    }

    fn raw_value(&self) -> String {
        self.varchar.base.value.to_php_string()
    }

    /// Nice($showNative = false)
    pub fn nice(&self, show_native: bool) -> String {
        if show_native {
            return self.get_native_name();
        }
        self.get_short_name()
    }

    /// RFC1766()
    pub fn rfc1766(&self) -> String {
        I18n::convert_rfc1766(&self.raw_value())
    }

    /// getShortName(): IntlLocales::languageName() – Locale::getDisplayLanguage() in the current locale
    /// (the code of a language ICU does not name; an empty locale is ICU's default en_US_POSIX)
    pub fn get_short_name(&self) -> String {
        Locale::get_display_language(&self.raw_value(), &I18n::get_locale()).unwrap_or_default()
    }

    /// getLongName(): IntlLocales::localeName() – Locale::getDisplayName() in the current locale
    pub fn get_long_name(&self) -> String {
        Locale::get_display_name(&self.raw_value(), &I18n::get_locale()).unwrap_or_default()
    }

    /// getNativeName(): the short name in the field's own locale
    pub fn get_native_name(&self) -> String {
        let locale = self.raw_value();
        I18n::with_locale(&locale, || self.get_short_name())
    }
}

impl DBFieldTrait for DBLocale {
    fn base(&self) -> &DBFieldBase {
        &self.varchar.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.varchar.base
    }
    fn class(&self) -> &'static str {
        DB_LOCALE
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_LOCALE, DB_VARCHAR, DB_STRING, DB_FIELD].contains(&class)
    }
    super::db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
    db_varchar_forward!(require_field, get_field_spec, scaffold_form_field, validator_arg);

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        let s = PhpValue::Str;
        Some(match method {
            "nice" => s(self.nice(args.first().is_some_and(|v| v.truthy()))),
            "rfc1766" => s(self.rfc1766()),
            "getshortname" => s(self.get_short_name()),
            "getlongname" => s(self.get_long_name()),
            "getnativename" => s(self.get_native_name()),
            _ => return db_varchar::call(self, method, args),
        })
    }
}

impl DBStringTrait for DBLocale {}

impl DBVarcharTrait for DBLocale {
    fn varchar(&self) -> &DBVarchar {
        &self.varchar
    }
}
