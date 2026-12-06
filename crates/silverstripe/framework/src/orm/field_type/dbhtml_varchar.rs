//! `SilverStripe\ORM\FieldType\DBHTMLVarchar` – a DBVarchar holding HTML: output without XML encoding,
//! shortcodes optionally processed (`shortcodes` option), an HTMLEditorField in the CMS.

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{self, DBStringTrait, DB_STRING};
use super::db_varchar::{self, db_varchar_forward, DBVarchar, DBVarcharTrait, DB_VARCHAR};
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::html_editor::html_editor_field::HTMLEditorField;
use crate::forms::text_field::TextField;
use crate::php_serialize::{Key, PhpValue};
use crate::view::Engine;

/// DBHTMLVarchar::class
pub const DBHTML_VARCHAR: &str = "SilverStripe\\ORM\\FieldType\\DBHTMLVarchar";

/// `ShortcodeParser::get_active()`: the parser of the `default` name (the shortcodes registered on it)
pub(crate) const ACTIVE_PARSER: &str = "default";

/// `SilverStripe\ORM\FieldType\DBHTMLVarchar`: a short HTML string.
#[derive(Clone, Debug)]
pub struct DBHTMLVarchar {
    /// The DBVarchar properties (the PHP parent class).
    pub varchar: DBVarchar,
    /// protected bool $processShortcodes
    pub process_shortcodes: bool,
}

impl DBHTMLVarchar {
    /// __construct() (DBVarchar's)
    pub fn new(name: Option<&str>, size: i64, options: Vec<(String, PhpValue)>) -> DBHTMLVarchar {
        let mut f = DBHTMLVarchar { varchar: DBVarchar::alloc(name, size), process_shortcodes: false };
        f.init(db_string::construct_options(options));
        f
    }

    /// getProcessShortcodes()
    pub fn get_process_shortcodes(&self) -> bool {
        self.process_shortcodes
    }

    /// setProcessShortcodes()
    pub fn set_process_shortcodes(&mut self, process: bool) {
        self.process_shortcodes = process;
    }
}

/// `RAW(): ?string` of an HTML field: the value (shortcodes parsed when processed) through the nullable
/// string return type (a scalar is cast, an array is a TypeError)
pub(crate) fn raw(value: &PhpValue, process_shortcodes: bool, method: &str) -> PhpValue {
    if process_shortcodes {
        let content = super::db_field::arg_string(value.clone(), "SilverStripe\\View\\Parsers\\ShortcodeParser::parse()");
        return PhpValue::Str(crate::view::parsers::shortcode_parser::parse_named(ACTIVE_PARSER, &content));
    }
    match value {
        PhpValue::Null => PhpValue::Null,
        PhpValue::Array(_) | PhpValue::Object(..) => panic!("TypeError: {method}: Return value must be of type ?string, array returned"),
        v => PhpValue::Str(v.to_php_string()),
    }
}

/// CDATA() of an HTML field
pub(crate) fn cdata(raw: &PhpValue) -> String {
    format!("<![CDATA[{}]]>", raw.to_php_string().replace("]]>", "]]]]><![CDATA[>"))
}

/// getSchemaValue() of an HTML field: `['html' => RAW()]` when RAW() is truthy
pub(crate) fn schema_value(raw: PhpValue) -> PhpValue {
    if raw.truthy() {
        return PhpValue::Array(vec![(Key::Str("html".into()), raw)]);
    }
    PhpValue::Null
}

/// exists() of an HTML field: on the value, without processing shortcodes
pub(crate) fn exists(value: &PhpValue) -> bool {
    value.truthy() || matches!(value, PhpValue::Str(s) if !s.is_empty())
}

impl DBFieldTrait for DBHTMLVarchar {
    fn base(&self) -> &DBFieldBase {
        &self.varchar.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.varchar.base
    }
    fn class(&self) -> &'static str {
        DBHTML_VARCHAR
    }
    fn is_a(&self, class: &str) -> bool {
        [DBHTML_VARCHAR, DB_VARCHAR, DB_STRING, DB_FIELD].contains(&class)
    }
    db_string::db_string_forward!(prep_value_for_db, write_to_manipulation);
    db_varchar_forward!(require_field, get_field_spec, validator_arg);

    /// setOptions(): the `shortcodes` option, then DBString's
    fn set_options(&mut self, options: Vec<(String, PhpValue)>) {
        if let Some((_, v)) = options.iter().find(|(k, _)| k == "shortcodes") {
            self.set_process_shortcodes(v.truthy());
        }
        db_string::set_options(self, options)
    }

    /// forTemplate(): suppress XML encoding for DBHtmlText
    fn for_template(&self) -> String {
        self.raw().to_php_string()
    }

    /// RAW()
    fn raw(&self) -> PhpValue {
        raw(&self.varchar.base.value, self.process_shortcodes, "SilverStripe\\ORM\\FieldType\\DBHTMLVarchar::RAW()")
    }

    /// CDATA()
    fn cdata(&self) -> String {
        cdata(&self.raw())
    }

    /// scaffoldFormField(): an HTMLEditorField
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(HTMLEditorField::new(&self.get_name(), title, PhpValue::Null, None)))
    }

    /// scaffoldSearchField(): a TextField
    fn scaffold_search_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(TextField::new(&self.get_name(), title, PhpValue::str(""), None)))
    }

    /// getSchemaValue(): form schema format as HTML
    fn get_schema_value(&self) -> PhpValue {
        schema_value(self.raw())
    }

    /// exists(): optimisation: don't process shortcode just for exists()
    fn exists(&self) -> bool {
        exists(&self.varchar.base.value)
    }

    /// the Injector's `ProcessShortcodes` property (the `HTMLText` service)
    fn set_injected_property(&mut self, property: &str, value: PhpValue) {
        if property == "ProcessShortcodes" {
            self.set_process_shortcodes(value.truthy());
        }
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        match method {
            "getprocessshortcodes" => Some(PhpValue::Bool(self.process_shortcodes)),
            _ => db_varchar::call(self, method, args),
        }
    }
}

impl DBStringTrait for DBHTMLVarchar {
    /// Plain(): strip out HTML, convert back to plain text
    fn plain(&self) -> String {
        let text = crate::view::dbfield::strip_tags(&self.raw().to_php_string());
        crate::view::dbfield::php_trim(&crate::core::convert::xml2raw(&text)).to_string()
    }
}

impl DBVarcharTrait for DBHTMLVarchar {
    fn varchar(&self) -> &DBVarchar {
        &self.varchar
    }
}
