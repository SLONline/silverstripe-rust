//! `SilverStripe\CMS\Forms\SiteTreeURLSegmentField` – the URLSegment of a page: a preview link to the
//! page with an inline editor.

use framework::control::{join_links, rawurldecode};
use framework::forms::form_field::{self, FormFieldTrait};

use framework::forms::text_field::{self, TextField, TEXT_FIELD};
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::value::Value;

/// The PHP class name of SiteTreeURLSegmentField.
pub const CLASS: &str = "SilverStripe\\CMS\\Forms\\SiteTreeURLSegmentField";
const ANCESTRY: &[&str] = &[CLASS, TEXT_FIELD, form_field::FORM_FIELD];
pub use super::site_tree_url_segment_field_readonly::CLASS as CLASS_READONLY;
use super::site_tree_url_segment_field_readonly::{SiteTreeURLSegmentFieldReadonly, ANCESTRY as ANCESTRY_READONLY};

/// `SilverStripe\CMS\Forms\SiteTreeURLSegmentField`: the URL segment field of a page.
#[derive(Clone)]
pub struct SiteTreeURLSegmentField {
    /// The TextField base.
    pub text_field: TextField,
    /// `$helpText`
    pub help_text: Option<String>,
    /// `$urlPrefix`
    pub url_prefix: Option<String>,
    /// `$urlSuffix`
    pub url_suffix: Option<String>,
    /// `$defaultUrl`
    pub default_url: Option<String>,
    /// a SiteTreeURLSegmentField_Readonly
    pub readonly_class: bool,
}

/// allowed_actions
pub const ALLOWED_ACTIONS: &[&str] = &["suggest"];

impl SiteTreeURLSegmentField {
    /// suggest(): `Err` is the httpError(405) message for an empty value, else the JSON
    /// `{"value": …}` of a valid URL segment generated from `value` for the page of the form
    /// (`getPage()`: the record of the form's ID field, a singleton without one)
    pub fn suggest(ds: &framework::orm::DataStore, page_id: i64, value: Option<&str>, t: &framework::view::i18n::Translator) -> Result<String, String> {
        use crate::model::site_tree::{SiteTree, CLASS as SITE_TREE};
        use framework::orm::data_list::DataList;
        use framework::orm::data_object::DataObject;
        let Some(value) = value.filter(|v| !v.is_empty() && *v != "0") else {
            return Err(t.t(&format!("{CLASS}.EMPTY"), "Please enter a URL segment or click cancel", &[]));
        };
        let mut page = match (page_id > 0).then(|| DataList::create(SITE_TREE).by_id(ds, page_id).ok().flatten()).flatten() {
            Some(p) => p,
            None => DataObject::create(ds, SITE_TREE),
        };
        // the same as SiteTree::onBeforeWrite()
        let segment = SiteTree::generate_url_segment(&page, value);
        page.set_field("URLSegment", PhpValue::Str(segment));
        let mut count = 2;
        let suffix = regex::Regex::new(r"-[0-9]+$").unwrap();
        while !SiteTree::valid_url_segment(ds, &page).unwrap_or(true) {
            let base = suffix.replace(&page.get_str("URLSegment"), "").into_owned();
            page.set_field("URLSegment", PhpValue::Str(format!("{base}-{count}")));
            count += 1;
        }
        Ok(PhpValue::assoc(vec![("value", page.get_field("URLSegment"))]).json_encode())
    }

    /// TextField::__construct($name, $title)
    pub fn new(name: &str, title: Option<PhpValue>) -> SiteTreeURLSegmentField {
        SiteTreeURLSegmentField { text_field: TextField::parent(name, title, None), help_text: None, url_prefix: None, url_suffix: None, default_url: None, readonly_class: false }
    }

    /// setHelpText()
    pub fn set_help_text(&mut self, s: &str) {
        self.help_text = Some(s.to_string());
    }

    /// getHelpText()
    pub fn get_help_text(&self) -> Option<String> {
        self.help_text.clone()
    }

    /// setURLPrefix()
    pub fn set_url_prefix(&mut self, url: &str) {
        self.url_prefix = Some(url.to_string());
    }

    /// getURLPrefix(): always ends with one slash
    pub fn get_url_prefix(&self) -> String {
        format!("{}/", self.url_prefix.as_deref().unwrap_or("").trim_end_matches('/'))
    }

    /// getURLSuffix()
    pub fn get_url_suffix(&self) -> Option<String> {
        self.url_suffix.clone()
    }

    /// setURLSuffix()
    pub fn set_url_suffix(&mut self, suffix: &str) {
        self.url_suffix = Some(suffix.to_string());
    }

    /// getDefaultURL()
    pub fn get_default_url(&self) -> Option<String> {
        self.default_url.clone()
    }

    /// setDefaultURL()
    pub fn set_default_url(&mut self, url: &str) {
        self.default_url = Some(url.to_string());
    }

    /// getURL()
    pub fn get_url(&self) -> String {
        let value = self.get_value().to_php_string();
        join_links(&[&self.get_url_prefix(), &value, self.get_url_suffix().as_deref().unwrap_or("")])
    }
}

impl FormFieldTrait for SiteTreeURLSegmentField {
    framework::form_field_boilerplate!(text_field.form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        if self.readonly_class { ANCESTRY_READONLY } else { ANCESTRY }
    }
    /// performReadonlyTransformation(): a SiteTreeURLSegmentField_Readonly copy keeping the URL parts
    /// (SiteTreeURLSegmentField_Readonly::performReadonlyTransformation(): clone)
    fn perform_readonly_transformation(&self) -> form_field::FieldRc {
        if self.readonly_class {
            // SiteTreeURLSegmentField_Readonly::performReadonlyTransformation()
            return SiteTreeURLSegmentFieldReadonly::perform_readonly_transformation(self);
        }
        SiteTreeURLSegmentFieldReadonly::from_field(self)
    }
    /// getFormattedValue(): rawurldecode($this->value)
    fn get_formatted_value(&self) -> PhpValue {
        PhpValue::Str(rawurldecode(&self.get_value().to_php_string()))
    }
    /// getAttributes()
    fn get_attributes(&self) -> PhpValue {
        text_field::get_attributes(self, &self.text_field).merge(&PhpValue::assoc(vec![
            ("data-prefix", PhpValue::Str(self.get_url_prefix())),
            ("data-suffix", self.get_url_suffix().into()),
            ("data-default-url", self.get_default_url().into()),
        ]))
    }
    /// Type()
    fn type_(&self) -> Option<String> {
        Some("text urlsegment".into())
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        text_field::get_schema_data_defaults(self, &self.text_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        text_field::get_schema_validation(self, &self.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<framework::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.text_field, method)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        Some(match name {
            "url" | "geturl" => Value::text(self.get_url()),
            "helptext" | "gethelptext" => self.help_text.as_deref().map(Value::text).unwrap_or(Value::Null),
            "urlprefix" | "geturlprefix" => Value::text(self.get_url_prefix()),
            "urlsuffix" | "geturlsuffix" => self.url_suffix.as_deref().map(Value::text).unwrap_or(Value::Null),
            "defaulturl" | "getdefaulturl" => self.default_url.as_deref().map(Value::text).unwrap_or(Value::Null),
            _ => return form_field::lookup(self, name, args, r),
        })
    }
}
