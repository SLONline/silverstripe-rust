//! `SilverStripe\Core\Validation\FieldValidation\CompositeFieldValidator` – validates the children of a
//! CompositeField.

use super::field_validator::{FieldValidator, FieldValidatorBase};
use crate::forms::form_field::FieldRc;
use crate::forms::validation::ValidationResult;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

pub struct CompositeFieldValidator {
    pub base: FieldValidatorBase,
    /// the value: the children (`$this->getChildren()->toArray()`)
    pub children: Vec<FieldRc>,
}

impl CompositeFieldValidator {
    pub fn new(name: &str, children: Vec<FieldRc>) -> Self {
        // the value is an array, never null
        CompositeFieldValidator { base: FieldValidatorBase::new(name, PhpValue::arr()), children }
    }
}

impl FieldValidator for CompositeFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.base
    }
    /// CompositeFieldValidator::validateValue()
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let mut result = ValidationResult::new();
        for child in &self.children {
            result.combine_and(&child.borrow().validate(t));
        }
        result
    }
}
