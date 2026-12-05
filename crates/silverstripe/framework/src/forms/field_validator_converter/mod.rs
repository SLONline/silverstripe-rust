//! `SilverStripe\Forms\FieldValidatorConverter\FieldValidatorConverterInterface` and
//! `FieldValidatorConverterTrait`: a field whose internal value (a date / time) the field validators show in
//! the field's frontend format.

/// FieldValidatorConverterInterface
pub trait FieldValidatorConverterInterface: Clone + 'static {
    /// internalToFrontend(mixed $value): ?string
    fn internal_to_frontend(&self, value: &crate::php_serialize::PhpValue) -> Option<String>;

    /// FieldValidatorConverterTrait::getFieldValidatorConverter(): `fn ($value) => $this->internalToFrontend($value)`
    fn get_field_validator_converter(&self) -> Box<dyn Fn(&str) -> Option<String>> {
        let this = self.clone();
        Box::new(move |value: &str| this.internal_to_frontend(&crate::php_serialize::PhpValue::str(value)))
    }
}
