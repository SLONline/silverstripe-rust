//! `SilverStripe\Forms\Validation\CompositeValidator` – runs several validators and combines their results.

use std::any::Any;

use super::validator::{Validator, ValidatorBase, VALIDATOR};
use super::ValidationResult;
use crate::forms::form::Form;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name (`SilverStripe\Forms\Validation\CompositeValidator`).
pub const COMPOSITE_VALIDATOR: &str = "SilverStripe\\Forms\\Validation\\CompositeValidator";
const ANCESTRY: &[&str] = &[COMPOSITE_VALIDATOR, VALIDATOR];

/// `CompositeValidator`: runs several validators and combines their results.
pub struct CompositeValidator {
    /// The Validator base state.
    pub validator: ValidatorBase,
    /// The validators, in order.
    pub validators: Vec<Box<dyn Validator>>,
}

impl CompositeValidator {
    /// `CompositeValidator::__construct(array $validators = [])`.
    pub fn new(validators: Vec<Box<dyn Validator>>) -> CompositeValidator {
        CompositeValidator { validator: ValidatorBase::default(), validators }
    }

    /// `addValidator()`.
    pub fn add_validator(&mut self, validator: Box<dyn Validator>) {
        self.validators.push(validator);
    }

    /// `getValidators()`.
    pub fn get_validators(&self) -> &[Box<dyn Validator>] {
        &self.validators
    }

    /// CompositeValidator::getValidatorsByType()
    pub fn get_validators_by_type(&self, class: &str) -> Vec<&dyn Validator> {
        self.validators.iter().filter(|v| v.class_ancestry().contains(&class)).map(|v| v.as_ref()).collect()
    }

    /// CompositeValidator::removeValidatorsByType()
    pub fn remove_validators_by_type(&mut self, class: &str) {
        self.validators.retain(|v| !v.class_ancestry().contains(&class));
    }
}

impl Validator for CompositeValidator {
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

    /// CompositeValidator::validate()
    fn validate(&mut self, form: &Form, t: &Translator) -> ValidationResult {
        self.validator.result = ValidationResult::new();
        if !self.validator.enabled {
            return self.validator.result.clone();
        }
        for v in &mut self.validators {
            let r = v.validate(form, t);
            self.validator.result.combine_and(&r);
        }
        self.validator.result.clone()
    }

    /// CompositeValidator::php()
    fn php(&mut self, form: &Form, data: &PhpValue, t: &Translator) -> bool {
        for v in &mut self.validators {
            if v.php(form, data, t) {
                continue;
            }
            let r = v.base().result.clone();
            self.validator.result.combine_and(&r);
        }
        self.validator.result.is_valid()
    }

    fn field_is_required(&self, field_name: &str) -> bool {
        self.validators.iter().any(|v| v.field_is_required(field_name))
    }

    fn can_be_cached(&self) -> bool {
        self.validators.iter().all(|v| v.can_be_cached())
    }
}
