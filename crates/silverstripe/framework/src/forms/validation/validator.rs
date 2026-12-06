//! `SilverStripe\Forms\Validation\Validator` – base of form validators.
//!
//! PHP keeps the form in `$this->form` (set by Form::setValidator()); here the form is passed to validate() and
//! php() since the validator itself is owned by the form.

use std::any::Any;

use super::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::forms::form::Form;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name (`SilverStripe\Forms\Validation\Validator`).
pub const VALIDATOR: &str = "SilverStripe\\Forms\\Validation\\Validator";

/// The state every Validator has (its result and whether it is enabled).
pub struct ValidatorBase {
    /// `$result`: the result of the last validation.
    pub result: ValidationResult,
    /// `$enabled`: false after removeValidation().
    pub enabled: bool,
}

impl Default for ValidatorBase {
    fn default() -> Self {
        ValidatorBase { result: ValidationResult::new(), enabled: true }
    }
}

/// `SilverStripe\Forms\Validation\Validator`: a form validator.
pub trait Validator: Any {
    /// The base state.
    fn base(&self) -> &ValidatorBase;
    /// The base state, mutable.
    fn base_mut(&mut self) -> &mut ValidatorBase;
    /// The validator as `Any`, for downcasting to its concrete type.
    fn as_any(&self) -> &dyn Any;
    /// The PHP class names of the validator and its parents (for `is_a()`).
    fn class_ancestry(&self) -> &'static [&'static str];

    /// Validator::php($data)
    fn php(&mut self, form: &Form, data: &PhpValue, t: &Translator) -> bool;

    /// Validator::validate()
    fn validate(&mut self, form: &Form, t: &Translator) -> ValidationResult {
        validate(self, form, t)
    }

    /// Validator::fieldIsRequired()
    fn field_is_required(&self, _field_name: &str) -> bool {
        false
    }

    /// Validator::removeValidation()
    fn remove_validation(&mut self) {
        self.base_mut().enabled = false;
        self.base_mut().result = ValidationResult::new();
    }

    /// Validator::canBeCached()
    fn can_be_cached(&self) -> bool {
        false
    }
}

/// Validator::validate()
pub fn validate<V: Validator + ?Sized>(v: &mut V, form: &Form, t: &Translator) -> ValidationResult {
    v.base_mut().result = ValidationResult::new();
    if v.base().enabled {
        let data = form.get_data();
        v.php(form, &data, t);
    }
    v.base().result.clone()
}

impl dyn Validator {
    /// Validator::validationError()
    pub fn validation_error(&mut self, field_name: &str, message: &str, message_type: &str) {
        self.base_mut().result.add_field_error_cast(field_name, message, message_type, CAST_TEXT);
    }

    /// Validator::getErrors()
    pub fn get_errors(&self) -> PhpValue {
        self.base().result.get_messages()
    }

    /// `getResult()`.
    pub fn get_result(&self) -> &ValidationResult {
        &self.base().result
    }

    /// `setEnabled()`.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.base_mut().enabled = enabled;
    }

    /// `getEnabled()`.
    pub fn get_enabled(&self) -> bool {
        self.base().enabled
    }

    /// Whether the validator is an instance of this PHP class (`instanceof`).
    pub fn is_a(&self, class: &str) -> bool {
        self.class_ancestry().contains(&class)
    }

    /// Downcast to the concrete validator type.
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.as_any().downcast_ref()
    }
}

#[allow(unused)]
const _DEFAULT_TYPE: &str = TYPE_ERROR;
