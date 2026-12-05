//! `SilverStripe\ORM\FieldType\DBString` – the abstract base of the string fields: the `nullifyEmpty`
//! option, an empty string default, the string `exists()` / `prepValueForDB()` and the text template
//! methods. An abstract class: its methods are the defaults of [`DBStringTrait`] and, for the DBField
//! methods it overrides, the free functions here that implementors forward to ([`db_string_forward!`]).

use super::db_field::{parent, set_field, DBFieldTrait};
use crate::i18n::i18n::I18n;
use crate::php_serialize::PhpValue;

/// DBString::class
pub const DB_STRING: &str = "SilverStripe\\ORM\\FieldType\\DBString";

/// DBString's own methods
pub trait DBStringTrait: DBFieldTrait {
    /// setNullifyEmpty()
    fn set_nullify_empty(&mut self, value: bool) {
        self.base_mut().set_option("nullifyEmpty", PhpValue::Bool(value));
    }

    /// getNullifyEmpty()
    fn get_nullify_empty(&self) -> bool {
        self.base().option("nullifyEmpty").is_some_and(|v| !v.is_empty())
    }

    /// isEmptyValue()
    fn is_empty_value(&self, value: &PhpValue) -> bool {
        !value.is_scalar() || value.to_php_string().is_empty()
    }

    /// LimitCharacters($limit = 20, $add = false)
    fn limit_characters(&self, limit: i64, add: Option<&str>) -> String {
        let value = self.plain();
        if mb_strlen(&value) as i64 <= limit {
            return value;
        }
        add_ellipsis(self, mb_substr(&value, 0, limit), add)
    }

    /// LimitCharactersToClosestWord($limit = 20, $add = false)
    fn limit_characters_to_closest_word(&self, limit: i64, add: Option<&str>) -> String {
        // Safely convert to plain text
        let value = self.plain();
        // Determine if value exceeds limit before limiting characters
        if mb_strlen(&value) as i64 <= limit {
            return value;
        }
        // Limit to character limit
        let value = mb_substr(&value, 0, limit);
        // If value exceeds limit, strip punctuation off the end to the last space and apply ellipsis;
        // mb_strrpos() false (no space) is a length of 0
        let space = value.chars().collect::<Vec<_>>().iter().rposition(|c| *c == ' ').unwrap_or(0) as i64;
        let cut = mb_substr(&value, 0, space);
        // '/[^\w_]+$/' without the u modifier: every byte of a multibyte character is a non-word byte
        let trimmed = cut.trim_end_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).to_string();
        add_ellipsis(self, trimmed, add)
    }

    /// LimitWordCount($numWords = 26, $add = false)
    fn limit_word_count(&self, num_words: i64, add: Option<&str>) -> String {
        let value = self.plain();
        let words: Vec<&str> = value.split(' ').collect();
        if words.len() as i64 <= num_words {
            return value;
        }
        // Limit
        let words = &words[..num_words.max(0) as usize];
        add_ellipsis(self, words.join(" "), add)
    }

    /// LowerCase()
    fn lower_case(&self) -> String {
        self.raw().to_php_string().to_lowercase()
    }

    /// UpperCase()
    fn upper_case(&self) -> String {
        self.raw().to_php_string().to_uppercase()
    }

    /// Plain()
    fn plain(&self) -> String {
        crate::view::dbfield::php_trim(&self.raw().to_php_string()).to_string()
    }

    /// defaultEllipsis()
    fn default_ellipsis(&self) -> String {
        I18n::t(&format!("{DB_STRING}.ELLIPSIS"), Some("…"), &[])
    }
}

/// DBString's public methods by name (then DBField's)
pub fn call<T: DBStringTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    let int = |i: usize, d: i64| args.get(i).map(|v| v.to_int()).unwrap_or(d);
    // string|false $add
    let add = args.get(1).filter(|v| **v != PhpValue::Bool(false)).map(|v| v.to_php_string());
    let s = PhpValue::Str;
    Some(match method {
        "setnullifyempty" | "setoptions" => return None,
        "getnullifyempty" => PhpValue::Bool(this.get_nullify_empty()),
        "limitcharacters" => s(this.limit_characters(int(0, 20), add.as_deref())),
        "limitcharacterstoclosestword" => s(this.limit_characters_to_closest_word(int(0, 20), add.as_deref())),
        "limitwordcount" => s(this.limit_word_count(int(0, 26), add.as_deref())),
        "lowercase" => s(this.lower_case()),
        "uppercase" => s(this.upper_case()),
        "plain" => s(this.plain()),
        "defaultellipsis" => s(this.default_ellipsis()),
        _ => return parent::call(this, method, args),
    })
}

/// addEllipsis() (private)
fn add_ellipsis<T: DBStringTrait + ?Sized>(this: &T, string: String, add: Option<&str>) -> String {
    let add = add.map(String::from).unwrap_or_else(|| this.default_ellipsis());
    string + &add
}

/// mb_strlen()
pub(crate) fn mb_strlen(s: &str) -> usize {
    s.chars().count()
}

/// mb_substr($s, $start, $length) for a non-negative start (a negative length counts from the end)
pub(crate) fn mb_substr(s: &str, start: i64, length: i64) -> String {
    let n = s.chars().count() as i64;
    let start = start.clamp(0, n);
    let end = if length < 0 { (n + length).max(start) } else { (start + length).min(n) };
    s.chars().skip(start as usize).take((end - start) as usize).collect()
}

/// DBString::__construct(): `nullifyEmpty` true and an empty string default unless given
pub fn construct_options(mut options: Vec<(String, PhpValue)>) -> Vec<(String, PhpValue)> {
    if !options.iter().any(|(k, _)| k == "nullifyEmpty") {
        options.push(("nullifyEmpty".into(), PhpValue::Bool(true)));
    }
    if !options.iter().any(|(k, _)| k == "default") {
        options.push(("default".into(), PhpValue::str("")));
    }
    options
}

/// DBString::setOptions()
pub fn set_options<T: DBStringTrait + ?Sized>(this: &mut T, options: Vec<(String, PhpValue)>) {
    this.base_mut().options = options.clone();
    if let Some((_, v)) = options.iter().find(|(k, _)| k == "nullifyEmpty") {
        let b = v.truthy();
        set_field(&mut this.base_mut().options, "nullifyEmpty", PhpValue::Bool(b));
    }
    if let Some((_, default)) = options.iter().find(|(k, _)| k == "default") {
        let mut default = default.clone();
        if this.get_nullify_empty() && this.is_empty_value(&default) {
            default = PhpValue::Null;
        }
        this.set_default_value(default);
    }
}

/// DBString::exists(): all truthy values and non-empty strings exist ('0' but not (int)0)
pub fn exists<T: DBStringTrait + ?Sized>(this: &T) -> bool {
    let value = this.raw();
    value.truthy() || matches!(&value, PhpValue::Str(s) if !s.is_empty())
}

/// DBString::prepValueForDB()
pub fn prep_value_for_db<T: DBStringTrait + ?Sized>(this: &T, value: &PhpValue) -> PhpValue {
    // Cast non-empty value
    if !this.is_empty_value(value) {
        return PhpValue::Str(value.to_php_string());
    }
    // Return "empty" value
    if this.get_nullify_empty() || value.is_null() {
        return PhpValue::Null;
    }
    PhpValue::str("")
}

/// DBString::writeToManipulation(): without nullifyEmpty the empty string goes to the database as is
pub fn write_to_manipulation<T: DBStringTrait + ?Sized>(this: &T, fields: &mut Vec<(String, PhpValue)>) {
    if !this.get_nullify_empty() && this.get_value() == PhpValue::str("") {
        set_field(fields, &this.base().name.clone().unwrap_or_default(), PhpValue::str(""));
    } else {
        parent::write_to_manipulation(this, fields);
    }
}

/// DBString::forTemplate(): nl2br() of DBField::forTemplate() (XML())
pub fn for_template<T: DBStringTrait + ?Sized>(this: &T) -> String {
    crate::view::dbfield::nl2br(&this.xml())
}

/// DBString's overrides of DBField methods, as trait methods forwarding to this module
/// (`db_string_forward!(exists, for_template)` inside an `impl DBFieldTrait`)
macro_rules! db_string_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_string::db_string_forward!(@ $m); )* };
    (@set_options) => {
        fn set_options(&mut self, options: Vec<(String, $crate::php_serialize::PhpValue)>) {
            $crate::orm::field_type::db_string::set_options(self, options)
        }
    };
    (@exists) => {
        fn exists(&self) -> bool {
            $crate::orm::field_type::db_string::exists(self)
        }
    };
    (@prep_value_for_db) => {
        fn prep_value_for_db(&self, value: &$crate::php_serialize::PhpValue) -> $crate::php_serialize::PhpValue {
            $crate::orm::field_type::db_string::prep_value_for_db(self, value)
        }
    };
    (@write_to_manipulation) => {
        fn write_to_manipulation(&self, fields: &mut Vec<(String, $crate::php_serialize::PhpValue)>) {
            $crate::orm::field_type::db_string::write_to_manipulation(self, fields)
        }
    };
    (@for_template) => {
        fn for_template(&self) -> String {
            $crate::orm::field_type::db_string::for_template(self)
        }
    };
    (@call) => {
        fn call(&self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_string::call(self, method, args)
        }
    };
    (@all) => {
        $crate::orm::field_type::db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template, call);
    };
}
pub(crate) use db_string_forward;
