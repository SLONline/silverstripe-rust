//! `SilverStripe\Forms\Validation\RequiredFieldsValidator` – the named fields must have a value.

use std::any::Any;

use super::validator::{Validator, ValidatorBase, VALIDATOR};
use super::CAST_TEXT;
use crate::forms::form::Form;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name (`SilverStripe\Forms\Validation\RequiredFieldsValidator`).
pub const REQUIRED_FIELDS_VALIDATOR: &str = "SilverStripe\\Forms\\Validation\\RequiredFieldsValidator";
const ANCESTRY: &[&str] = &[REQUIRED_FIELDS_VALIDATOR, VALIDATOR];

/// `private static bool $allow_whitespace_only = true`
pub const ALLOW_WHITESPACE_ONLY: bool = true;

/// `RequiredFieldsValidator`: the named fields must have a value.
pub struct RequiredFieldsValidator {
    /// The Validator base state.
    pub validator: ValidatorBase,
    /// `$required` (ArrayLib::valuekey – unique names in order)
    pub required: Vec<String>,
    /// `$allowWhitespaceOnly`: None uses the `allow_whitespace_only` config.
    pub allow_whitespace_only: Option<bool>,
}

impl RequiredFieldsValidator {
    /// RequiredFieldsValidator::__construct(...$required)
    pub fn new(required: &[&str]) -> RequiredFieldsValidator {
        let mut v = RequiredFieldsValidator { validator: ValidatorBase::default(), required: vec![], allow_whitespace_only: None };
        for r in required {
            v.add_required_field(r);
        }
        v
    }

    /// `getAllowWhitespaceOnly()`: the instance value, else the config.
    pub fn get_allow_whitespace_only(&self) -> bool {
        self.allow_whitespace_only.unwrap_or(ALLOW_WHITESPACE_ONLY)
    }

    /// `setAllowWhitespaceOnly()`.
    pub fn set_allow_whitespace_only(&mut self, allow: Option<bool>) {
        self.allow_whitespace_only = allow;
    }

    /// `addRequiredField()`: skips a name that is already required.
    pub fn add_required_field(&mut self, field: &str) {
        if !self.required.iter().any(|r| r == field) {
            self.required.push(field.into());
        }
    }

    /// `removeRequiredField()`.
    pub fn remove_required_field(&mut self, field: &str) {
        self.required.retain(|r| r != field);
    }

    /// RequiredFieldsValidator::appendRequiredFields()
    pub fn append_required_fields(&mut self, other: &RequiredFieldsValidator) {
        for r in other.get_required() {
            self.add_required_field(&r);
        }
    }

    /// `getRequired()`: the required field names.
    pub fn get_required(&self) -> Vec<String> {
        self.required.clone()
    }
}

/// strip_tags()
pub fn strip_tags(s: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"(?s)<[^>]*>?").unwrap()).replace_all(s, "").into_owned()
}

impl Validator for RequiredFieldsValidator {
    fn base(&self) -> &ValidatorBase {
        &self.validator
    }
    fn base_mut(&mut self) -> &mut ValidatorBase {
        &mut self.validator
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }

    /// RequiredFieldsValidator::php()
    fn php(&mut self, form: &Form, data: &PhpValue, t: &Translator) -> bool {
        let mut valid = true;
        let fields = form.fields();
        for field_name in self.required.clone() {
            if field_name.is_empty() || field_name == "0" {
                continue;
            }
            let form_field = fields
                .data_field_by_name(&field_name)
                .or_else(|| fields.get_data_fields(true).into_iter().find(|(n, _)| *n == field_name).map(|(_, f)| f));
            let value = data.get(&field_name).cloned().unwrap_or(PhpValue::Null);
            let is_has_one = form_field.as_ref().is_some_and(|f| crate::forms::has_one_relation_field_interface::is_has_one_relation_field(f.borrow().as_dyn()));
            let error = if value.is_array() {
                let is_file = form_field.as_ref().is_some_and(|f| f.borrow().as_dyn().is_a("SilverStripe\\Forms\\FileField"));
                if is_file && value.get("error").is_some_and(PhpValue::truthy) {
                    true
                } else if is_has_one && value.get("value").is_some_and(|v| !v.is_null()) {
                    let s = value.get("value").unwrap().to_php_string();
                    s == "0" || s.is_empty()
                } else {
                    value.count() == 0
                }
            } else {
                let mut s = value.to_php_string();
                if !self.get_allow_whitespace_only() {
                    s = s.trim_matches(char::is_whitespace).to_string();
                }
                if is_has_one {
                    s == "0" || s.is_empty()
                } else {
                    s.is_empty()
                }
            };
            if let (Some(f), true) = (form_field, error) {
                let f = f.borrow();
                let title = f.title();
                let title = if title.truthy() { title.to_php_string() } else { field_name.clone() };
                let mut message = t.t(
                    "SilverStripe\\Forms\\Form.FIELDISREQUIRED",
                    "{name} is required",
                    &[("name", strip_tags(&format!("\"{title}\"")))],
                );
                let custom = &f.base().custom_validation_message;
                if !custom.is_empty() && custom != "0" {
                    message = custom.clone();
                }
                self.validator.result.add_field_error_cast(&field_name, &message, "required", CAST_TEXT);
                valid = false;
            }
        }
        valid
    }

    fn field_is_required(&self, field_name: &str) -> bool {
        self.required.iter().any(|r| r == field_name)
    }

    fn remove_validation(&mut self) {
        self.validator.enabled = false;
        self.validator.result = super::ValidationResult::new();
        self.required.clear();
    }

    fn can_be_cached(&self) -> bool {
        self.required.is_empty()
    }
}
