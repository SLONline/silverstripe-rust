//! `SilverStripe\Core\Validation\FieldValidation\FieldValidationTrait` (form field side) – the
//! `$field_validators` config of the field's class resolved into validators: each FieldValidator class with
//! the field's name, its value for validation and the results of the configured arg calls (method names of
//! the field, null for a null argument). A class configured as `null` is disabled.
//!
//! The arg calls are answered by [`FormFieldTrait::validator_arg`] (PHP: `call_user_func([$this, $argCall])`),
//! the validators are constructed by [`create_field_validator`] (PHP: `Injector::createWithArgs()`).

use ::config::collections::config_collection_interface::Exclude;
use ::config::value::{ConfigValue, Key};

use super::composite_field_validator::CompositeFieldValidator;
use super::date_field_validator::DateFieldValidator;
use super::datetime_field_validator::DatetimeFieldValidator;
use super::decimal_field_validator::DecimalFieldValidator;
use super::email_field_validator::EmailFieldValidator;
use super::field_validator::FieldValidator;
use super::int_field_validator::{BooleanFieldValidator, IntFieldValidator, YearFieldValidator};
use super::multi_option_field_validator::MultiOptionFieldValidator;
use super::numeric_field_validator::NumericFieldValidator;
use super::option_field_validator::OptionFieldValidator;
use super::string_field_validator::StringFieldValidator;
use super::symfony_field_validators::{Constraint, SymfonyFieldValidator};
use super::time_field_validator::TimeFieldValidator;
use crate::core::config::config::Config;
use crate::forms::form_field::{self, FormFieldTrait};
use crate::php_serialize::PhpValue;

const NS: &str = "SilverStripe\\Core\\Validation\\FieldValidation\\";

/// The result of an arg call
pub enum ValidatorArg {
    /// A plain argument value.
    Value(PhpValue),
    /// getFieldValidatorConverter()
    Converter(Box<dyn Fn(&str) -> Option<String>>),
}

impl ValidatorArg {
    fn value(&self) -> PhpValue {
        match self {
            ValidatorArg::Value(v) => v.clone(),
            ValidatorArg::Converter(_) => PhpValue::Null,
        }
    }
    fn opt_int(&self) -> Option<i64> {
        let v = self.value();
        (!v.is_null()).then(|| v.to_int())
    }
    fn opt_string(&self) -> Option<String> {
        let v = self.value();
        (!v.is_null()).then(|| v.to_php_string())
    }
}

/// getClassesFromConfig(): the validator classes and their arg calls (None = a null argument), in config
/// order; a `Class: null` entry disables the class
pub fn get_classes_from_config(class: &str) -> Vec<(String, Vec<Option<String>>)> {
    let mut classes: Vec<(String, Vec<Option<String>>)> = vec![];
    let mut disabled: Vec<String> = vec![];
    let config = match Config::for_class(class).get("field_validators", Exclude::NONE) {
        Some(ConfigValue::Array(a)) => a,
        _ => return classes,
    };
    for (index_or_class, class_or_arg_calls_or_disable) in config.iter() {
        let (validator_class, arg_calls, disable) = match index_or_class {
            Key::Int(_) => (class_or_arg_calls_or_disable.to_php_string(), ConfigValue::Array(Default::default()), false),
            Key::Str(c) => (c.clone(), class_or_arg_calls_or_disable.clone(), class_or_arg_calls_or_disable.is_null()),
        };
        if disable {
            if !disabled.contains(&validator_class) {
                disabled.push(validator_class);
            }
            continue;
        }
        disabled.retain(|c| *c != validator_class);
        if !is_field_validator(&validator_class) {
            panic!("Class {validator_class} is not a FieldValidator");
        }
        let ConfigValue::Array(arg_calls) = arg_calls else {
            panic!("argCalls for FieldValidator {validator_class} is not an array");
        };
        // array_values(): the arg calls may have been defined with string keys
        let arg_calls: Vec<Option<String>> = arg_calls
            .iter()
            .enumerate()
            .map(|(i, (_, v))| match v {
                ConfigValue::Null => None,
                ConfigValue::Str(s) => Some(s.clone()),
                _ => panic!("argCall {i} for FieldValidator {validator_class} is not a string or null"),
            })
            .collect();
        match classes.iter_mut().find(|(c, _)| *c == validator_class) {
            Some(e) => e.1 = arg_calls,
            None => classes.push((validator_class, arg_calls)),
        }
    }
    classes.retain(|(c, _)| !disabled.contains(c));
    classes
}

/// `is_a($class, FieldValidator::class, true)` for the ported validators
fn is_field_validator(class: &str) -> bool {
    class.strip_prefix(NS).is_some_and(|short| {
        matches!(
            short,
            "FieldValidator"
                | "StringFieldValidator"
                | "OptionFieldValidator"
                | "MultiOptionFieldValidator"
                | "CompositeFieldValidator"
                | "DateFieldValidator"
                | "DatetimeFieldValidator"
                | "TimeFieldValidator"
                | "NumericFieldValidator"
                | "NumericNonStringFieldValidator"
                | "IntFieldValidator"
                | "BigIntFieldValidator"
                | "YearFieldValidator"
                | "BooleanFieldValidator"
                | "DecimalFieldValidator"
                | "EmailFieldValidator"
                | "UrlFieldValidator"
                | "IpFieldValidator"
                | "LocaleFieldValidator"
        )
    })
}

/// `Injector::inst()->createWithArgs($class, [$name, $value, ...$args])`
pub fn create_field_validator(class: &str, name: &str, field: &dyn FormFieldTrait, args: Vec<ValidatorArg>) -> Box<dyn FieldValidator> {
    // the value of a composite field: its children
    if class.strip_prefix(NS) == Some("CompositeFieldValidator") {
        return Box::new(CompositeFieldValidator::new(name, field.get_children_for_validation()));
    }
    create_validator(class, name, field.get_value_for_validation(), args).unwrap_or_else(|| panic!("FieldValidator {class} is not ported"))
}

/// `Injector::inst()->createWithArgs($class, [$name, $value, ...$args])` of a validator whose value is
/// a plain value (every validator but CompositeFieldValidator); None for a class that is not ported
pub fn create_validator(class: &str, name: &str, value: PhpValue, args: Vec<ValidatorArg>) -> Option<Box<dyn FieldValidator>> {
    // the converter argument (getFieldValidatorConverter()) taken out, its position kept as null
    let mut conv = None;
    let args: Vec<ValidatorArg> = args
        .into_iter()
        .map(|a| match a {
            ValidatorArg::Converter(c) => {
                conv = Some(c);
                ValidatorArg::Value(PhpValue::Null)
            }
            v => v,
        })
        .collect();
    let mut converter = || conv.take();
    let value = || value.clone();
    let arg = |i: usize| args.get(i);
    let int = |i: usize| arg(i).and_then(ValidatorArg::opt_int);
    let string = |i: usize| arg(i).and_then(ValidatorArg::opt_string);
    let options = |i: usize| arg(i).map(|a| a.value().values()).unwrap_or_default();
    let short = class.strip_prefix(NS).unwrap_or(class);
    Some(match short {
        "StringFieldValidator" => Box::new(StringFieldValidator::new(name, value(), int(0), int(1))),
        "OptionFieldValidator" => Box::new(OptionFieldValidator::new(name, value(), options(0))),
        "MultiOptionFieldValidator" => Box::new(MultiOptionFieldValidator::new(name, value(), options(0))),
        "DateFieldValidator" => {
            let (min, max) = (string(0), string(1));
            Box::new(DateFieldValidator::new(name, value(), min, max, converter()))
        }
        "DatetimeFieldValidator" => {
            let (min, max) = (string(0), string(1));
            Box::new(DatetimeFieldValidator::new(name, value(), min, max, converter()))
        }
        "TimeFieldValidator" => {
            let (min, max) = (string(0), string(1));
            Box::new(TimeFieldValidator::new(name, value(), min, max, converter()))
        }
        "NumericFieldValidator" => Box::new(NumericFieldValidator::new(name, value(), int(0), int(1))),
        "IntFieldValidator" => Box::new(IntFieldValidator::new(name, value(), int(0), int(1))),
        "YearFieldValidator" => Box::new(YearFieldValidator::new(name, value(), int(0), int(1))),
        "BooleanFieldValidator" => Box::new(BooleanFieldValidator::new(name, value())),
        "DecimalFieldValidator" => Box::new(DecimalFieldValidator::new(name, value(), int(0).unwrap_or(0), int(1).unwrap_or(0), int(2), int(3))),
        "EmailFieldValidator" => Box::new(EmailFieldValidator::new(name, value())),
        "UrlFieldValidator" => Box::new(SymfonyFieldValidator::new(name, value(), Constraint::Url)),
        "IpFieldValidator" => Box::new(SymfonyFieldValidator::new(name, value(), Constraint::Ip)),
        "LocaleFieldValidator" => Box::new(SymfonyFieldValidator::new(name, value(), Constraint::Locale)),
        _ => return None,
    })
}

/// getFieldValidators(): the validators of the field class's `$field_validators` config
pub fn get_field_validators(field: &dyn FormFieldTrait) -> Vec<Box<dyn FieldValidator>> {
    let class = field.class_ancestry().first().copied().unwrap_or(form_field::FORM_FIELD);
    let name = form_field::validation_name(field);
    get_classes_from_config(class)
        .into_iter()
        .map(|(validator_class, arg_calls)| {
            let args = arg_calls
                .iter()
                .map(|call| match call {
                    None => ValidatorArg::Value(PhpValue::Null),
                    Some(method) => field
                        .validator_arg(&method.to_lowercase())
                        .unwrap_or_else(|| panic!("Method {method} does not exist on {class}")),
                })
                .collect();
            create_field_validator(&validator_class, &name, field, args)
        })
        .collect()
}
