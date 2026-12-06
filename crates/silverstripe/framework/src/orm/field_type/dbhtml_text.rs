//! `SilverStripe\ORM\FieldType\DBHTMLText` – a DBText holding HTML: output without XML encoding, shortcodes
//! optionally processed (`shortcodes` option), a whitelist of tags kept on write (`whitelist` option), a
//! plain text conversion that keeps line and paragraph breaks.

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{self, DBStringTrait, DB_STRING};
use super::db_text::{self, db_text_forward, DBText, DBTextTrait, DB_TEXT};
use super::dbhtml_varchar::{cdata, exists, raw, schema_value};
use crate::control::RequestContext;
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::html_editor::html_editor_field::HTMLEditorField;
use crate::forms::text_field::TextField;
use crate::php_serialize::PhpValue;
use crate::view::parsers::html_value::HtmlValue;
use crate::view::Engine;

/// DBHTMLText::class
pub const DBHTML_TEXT: &str = "SilverStripe\\ORM\\FieldType\\DBHTMLText";

/// `SilverStripe\ORM\FieldType\DBHTMLText`: a long HTML string.
#[derive(Clone, Debug)]
pub struct DBHTMLText {
    /// The DBText properties (the PHP parent class).
    pub text: DBText,
    /// protected bool $processShortcodes
    pub process_shortcodes: bool,
    /// protected array $whitelist
    pub whitelist: Vec<String>,
}

impl DBHTMLText {
    /// __construct() (DBString's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBHTMLText {
        let mut f = DBHTMLText { text: DBText { base: DBFieldBase::new(name) }, process_shortcodes: false, whitelist: vec![] };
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

    /// getWhitelist()
    pub fn get_whitelist(&self) -> Vec<String> {
        self.whitelist.clone()
    }

    /// setWhitelist(): an array of tags or a comma separated string
    pub fn set_whitelist(&mut self, whitelist: &PhpValue) {
        self.whitelist = match whitelist {
            PhpValue::Array(a) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
            v => {
                static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
                RE.get_or_init(|| regex::Regex::new(r"\s*,\s*").unwrap()).split(&v.to_php_string()).map(String::from).collect()
            }
        };
    }

    /// AbsoluteLinks(): HTTP::absoluteURLs() of forTemplate() (the request gives the host)
    pub fn absolute_links(&self, req: &RequestContext) -> String {
        crate::control::http::absolute_urls(&self.for_template(), req)
    }

    /// whitelistContent(): without the elements (and body text) the whitelist does not allow
    pub fn whitelist_content(&self, value: &PhpValue) -> PhpValue {
        if self.whitelist.is_empty() {
            return value.clone();
        }
        let mut dom = HtmlValue::new(&value.to_php_string());
        let mut query = vec![];
        let mut text_filter = " | //body/text()";
        for tag in &self.whitelist {
            if tag == "text()" {
                // Disable text filter if allowed
                text_filter = "";
            } else {
                query.push(format!("not(self::{tag})"));
            }
        }
        let expression = format!("//body//*[{}]{text_filter}", query.join(" and "));
        use html5::xpath::{self, XNode};
        // an invalid expression (DOMXPath::query() false): nothing removed
        let nodes = xpath::query(&dom.dom, &expression, XNode::Root).unwrap_or_default();
        for n in nodes {
            if let XNode::Elem(id) | XNode::Text(id) = n {
                if dom.dom.parent(id).is_some() {
                    dom.dom.detach(id);
                }
            }
        }
        PhpValue::Str(dom.get_content())
    }
}

impl DBFieldTrait for DBHTMLText {
    fn base(&self) -> &DBFieldBase {
        &self.text.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.text.base
    }
    fn class(&self) -> &'static str {
        DBHTML_TEXT
    }
    fn is_a(&self, class: &str) -> bool {
        [DBHTML_TEXT, DB_TEXT, DB_STRING, DB_FIELD].contains(&class)
    }
    db_string::db_string_forward!(write_to_manipulation);
    db_text_forward!(require_field, get_field_spec);

    /// setOptions(): the `shortcodes` and `whitelist` options, then DBString's
    fn set_options(&mut self, options: Vec<(String, PhpValue)>) {
        if let Some((_, v)) = options.iter().find(|(k, _)| k == "shortcodes") {
            self.set_process_shortcodes(v.truthy());
        }
        if let Some((_, v)) = options.iter().find(|(k, _)| k == "whitelist") {
            self.set_whitelist(&v.clone());
        }
        db_string::set_options(self, options)
    }

    /// RAW()
    fn raw(&self) -> PhpValue {
        raw(&self.text.base.value, self.process_shortcodes, "SilverStripe\\ORM\\FieldType\\DBHTMLText::RAW()")
    }

    /// forTemplate(): suppress XML encoding for DBHtmlText
    fn for_template(&self) -> String {
        self.raw().to_php_string()
    }

    /// CDATA()
    fn cdata(&self) -> String {
        cdata(&self.raw())
    }

    /// prepValueForDB(): DBString's of the whitelisted content
    fn prep_value_for_db(&self, value: &PhpValue) -> PhpValue {
        db_string::prep_value_for_db(self, &self.whitelist_content(value))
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
        exists(&self.text.base.value)
    }

    /// the Injector's `ProcessShortcodes` property (the `HTMLText` service)
    fn set_injected_property(&mut self, property: &str, value: PhpValue) {
        if property == "ProcessShortcodes" {
            self.set_process_shortcodes(value.truthy());
        }
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        Some(match method {
            "getprocessshortcodes" => PhpValue::Bool(self.process_shortcodes),
            "getwhitelist" => PhpValue::list(self.whitelist.iter().map(|s| PhpValue::str(s.as_str())).collect()),
            "whitelistcontent" => self.whitelist_content(&args.first().cloned().unwrap_or(PhpValue::Null)),
            _ => return db_text::call(self, method, args),
        })
    }
}

impl DBStringTrait for DBHTMLText {
    /// Plain(): line and paragraph breaks kept, tags stripped, entities decoded
    fn plain(&self) -> String {
        crate::view::dbfield::html_plain(&self.raw().to_php_string())
    }
}

impl DBTextTrait for DBHTMLText {}
