//! `SilverStripe\ORM\FieldType\DBText` – a long string (`mediumtext` column) with the text summary
//! template methods. DBHTMLText embeds it and takes its methods through [`DBTextTrait`] and
//! `db_text_forward!`.

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{self, mb_substr, DBStringTrait, DB_STRING};
use crate::core::config::config::Config;
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::nullable_field::NullableField;
use crate::forms::text_field::TextField;
use crate::forms::textarea_field::TextareaField;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::php_serialize::PhpValue;
use crate::view::dbfield::{mb_stripos, nl2br, php_trim, raw2xml, regex_escape_bytes};
use crate::view::Engine;

/// DBText::class
pub const DB_TEXT: &str = "SilverStripe\\ORM\\FieldType\\DBText";

/// `SilverStripe\ORM\FieldType\DBText`: a long string.
#[derive(Clone, Debug)]
pub struct DBText {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
}

impl DBText {
    /// __construct($name = null, $options = []) (DBString's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBText {
        let mut f = DBText { base: DBFieldBase::new(name) };
        f.init(db_string::construct_options(options));
        f
    }
}

fn split_ws(s: &str) -> Vec<&str> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\s+").unwrap()).split(s).collect()
}

/// `!$value` of a string
fn falsy(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// DBText's own methods
pub trait DBTextTrait: DBStringTrait {
    /// LimitSentences($maxSentences = 2)
    fn limit_sentences(&self, max_sentences: i64) -> String {
        let value = self.plain();
        if falsy(&value) {
            return String::new();
        }
        // Do a word-search
        let words = split_ws(&value);
        let mut sentences = 0;
        static END: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        static TITLE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let end = END.get_or_init(|| regex::Regex::new(r"(!|\?|\.)$").unwrap());
        let title = TITLE.get_or_init(|| regex::Regex::new(r"(?i)(Dr|Mr|Mrs|Ms|Miss|Sr|Jr|No)\.$").unwrap());
        for (i, word) in words.iter().enumerate() {
            if end.is_match(word) && !title.is_match(word) {
                sentences += 1;
                if sentences >= max_sentences {
                    return words[..=i].join(" ");
                }
            }
        }
        // Failing to find the number of sentences requested, fallback to a logical default
        if max_sentences > 1 {
            return value;
        }
        // If searching for a single sentence (and there are none) just do a text summary
        self.summary(20, None)
    }

    /// FirstSentence()
    fn first_sentence(&self) -> String {
        self.limit_sentences(1)
    }

    /// Summary($maxWords = 50, $add = false)
    fn summary(&self, max_words: i64, add: Option<&str>) -> String {
        // Get plain-text version
        let value = self.plain();
        if falsy(&value) {
            return String::new();
        }
        // If no $ellipsis string is provided, use the default one.
        let add = add.map(String::from).unwrap_or_else(|| self.default_ellipsis());
        // Split on sentences (don't remove punctuation): preg_split('@(?<=[…])@')
        let separators: Vec<char> = Config::for_class(self.class()).get_strings("summary_sentence_separators").concat().chars().collect();
        let mut possible = vec![];
        let mut start = 0;
        for (i, c) in value.char_indices() {
            if separators.contains(&c) {
                possible.push(&value[start..i + c.len_utf8()]);
                start = i + c.len_utf8();
            }
        }
        possible.push(&value[start..]);
        let mut sentences: std::collections::VecDeque<&str> = possible.into_iter().map(php_trim).filter(|s| !falsy(s)).collect();
        let mut word_count = split_ws(sentences.front().copied().unwrap_or("")).len() as i64;
        // if the first sentence is too long, show only the first $maxWords words
        if word_count > max_words {
            let words: Vec<&str> = sentences.front().copied().unwrap_or("").split(' ').collect();
            let n = (max_words.max(0) as usize).min(words.len());
            return words[..n].join(" ") + &add;
        }
        // add each sentence while there are enough words to do so
        let mut result = String::new();
        loop {
            // Add next sentence
            result.push(' ');
            if let Some(s) = sentences.pop_front() {
                result.push_str(s);
            }
            // If more sentences to process, count number of words
            if let Some(next) = sentences.front() {
                word_count += split_ws(next).len() as i64;
            }
            if !(word_count < max_words && !sentences.is_empty() && !falsy(php_trim(sentences[0]))) {
                break;
            }
        }
        php_trim(&result).to_string()
    }

    /// FirstParagraph()
    fn first_paragraph(&self) -> String {
        let value = self.plain();
        if falsy(&value) {
            return String::new();
        }
        // Split paragraphs and return first
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(r"\n{2,}").unwrap()).split(&value).next().unwrap_or("").to_string()
    }

    /// ContextSummary($characters = 500, $keywords = null, $highlight = true, $prefix = false, $suffix = false);
    /// `keywords` None is `$_REQUEST['Search']`, which the caller passes (Rust has no request superglobal)
    fn context_summary(&self, characters: i64, keywords: Option<&str>, highlight: bool, prefix: Option<&str>, suffix: Option<&str>) -> String {
        let keywords = keywords.unwrap_or("");
        let prefix = prefix.map(String::from).unwrap_or_else(|| self.default_ellipsis() + " ");
        let suffix = suffix.map(String::from).unwrap_or_else(|| self.default_ellipsis());
        // Get raw text value, but XML encode it (as we'll be merging with HTML tags soon)
        let text = raw2xml(&self.plain());
        let keywords = raw2xml(keywords);
        let chars: Vec<char> = text.chars().collect();
        // Find the search string
        let position = if keywords.is_empty() || keywords == "0" { 0 } else { mb_stripos(&chars, &keywords).unwrap_or(0) as i64 };
        // We want to search string to be in the middle of our block to give it some context
        let mut position = (position as f64 - characters as f64 / 2.0).max(0.0).floor() as i64;
        if position > 0 {
            // We don't want to start mid-word
            let head = &chars[..(position as usize).min(chars.len())];
            let sp = head.iter().rposition(|&c| c == ' ').unwrap_or(0);
            let nl = head.iter().rposition(|&c| c == '\n').unwrap_or(0);
            position = sp.max(nl) as i64;
        }
        let mut summary = mb_substr(&text, position, characters);
        if highlight {
            // Add a span around all key words from the search term as well
            for piece in keywords.split(' ') {
                if piece.chars().count() > 2 {
                    // Maintain case of original string
                    let re = regex::bytes::Regex::new(&format!("(?i-u){}", regex_escape_bytes(piece))).unwrap();
                    summary = String::from_utf8_lossy(&re.replace_all(summary.as_bytes(), &b"<mark>$0</mark>"[..])).into_owned();
                }
            }
        }
        let mut summary = php_trim(&summary).to_string();
        // Add leading / trailing '...' if trimmed on either end
        if position > 0 {
            summary = format!("{prefix}{summary}");
        }
        if text.len() as i64 > characters + position {
            summary.push_str(&suffix);
        }
        nl2br(&summary)
    }
}

/// DBText::getFieldSpec() (`character set` / `collate` are the MySQLDatabase defaults the schema manager adds)
pub fn get_field_spec<T: DBTextTrait + ?Sized>(this: &T) -> FieldSpec {
    let default = Some(this.get_default_value()).filter(|d| !d.is_null());
    FieldSpec::Arr { ty: "text".into(), parts: Parts { datatype: "mediumtext".into(), default, ..Default::default() }, generated: None }
}

/// DBText::requireField()
pub fn require_field<T: DBTextTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) {
    let spec = this.get_field_spec(sm).unwrap_or_else(|| get_field_spec(this));
    sm.require_field(&this.get_table().unwrap_or_default(), &this.get_name(), &spec);
}

/// DBText::scaffoldFormField(): a TextareaField, in a NullableField without nullifyEmpty
pub fn scaffold_form_field<T: DBTextTrait + ?Sized>(this: &T, title: Option<PhpValue>, e: &Engine) -> Option<FieldRc> {
    let field = rc(TextareaField::new(&this.get_name(), title, PhpValue::Null));
    if !this.get_nullify_empty() {
        // Allow the user to select if it's null instead of automatically assuming empty string is
        return Some(rc(NullableField::new(field, None, &e.i18n)));
    }
    // Automatically determine null (empty string)
    Some(field)
}

/// DBText::scaffoldSearchField()
pub fn scaffold_search_field<T: DBTextTrait + ?Sized>(this: &T, title: Option<PhpValue>) -> Option<FieldRc> {
    Some(rc(TextField::new(&this.get_name(), title, PhpValue::str(""), None)))
}

/// DBText's public methods by name (then DBString's)
pub fn call<T: DBTextTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    let int = |i: usize, d: i64| args.get(i).map(|v| v.to_int()).unwrap_or(d);
    let str_or_false = |i: usize| args.get(i).filter(|v| **v != PhpValue::Bool(false)).map(|v| v.to_php_string());
    let s = PhpValue::Str;
    Some(match method {
        "limitsentences" => s(this.limit_sentences(int(0, 2))),
        "firstsentence" => s(this.first_sentence()),
        "summary" => s(this.summary(int(0, 50), str_or_false(1).as_deref())),
        "firstparagraph" => s(this.first_paragraph()),
        "contextsummary" => {
            let keywords = args.get(1).filter(|v| v.truthy()).map(|v| v.to_php_string());
            let highlight = args.get(2).map(|v| v.truthy()).unwrap_or(true);
            s(this.context_summary(int(0, 500), keywords.as_deref(), highlight, str_or_false(3).as_deref(), str_or_false(4).as_deref()))
        }
        _ => return db_string::call(this, method, args),
    })
}

/// DBText's overrides of DBField methods (with DBString's), for its subclasses
macro_rules! db_text_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_text::db_text_forward!(@ $m); )* };
    (@require_field) => {
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            $crate::orm::field_type::db_text::require_field(self, sm)
        }
    };
    (@get_field_spec) => {
        fn get_field_spec(&self, _sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) -> Option<$crate::orm::connect::db_schema_manager::FieldSpec> {
            Some($crate::orm::field_type::db_text::get_field_spec(self))
        }
    };
    (@scaffold_form_field) => {
        fn scaffold_form_field(&self, title: Option<$crate::php_serialize::PhpValue>, e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            $crate::orm::field_type::db_text::scaffold_form_field(self, title, e)
        }
    };
    (@scaffold_search_field) => {
        fn scaffold_search_field(&self, title: Option<$crate::php_serialize::PhpValue>, _e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            $crate::orm::field_type::db_text::scaffold_search_field(self, title)
        }
    };
    (@call) => {
        fn call(&self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_text::call(self, method, args)
        }
    };
}
pub(crate) use db_text_forward;

impl DBFieldTrait for DBText {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_TEXT
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_TEXT, DB_STRING, DB_FIELD].contains(&class)
    }
    db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
    db_text_forward!(require_field, get_field_spec, scaffold_form_field, scaffold_search_field, call);
}

impl DBStringTrait for DBText {}
impl DBTextTrait for DBText {}
