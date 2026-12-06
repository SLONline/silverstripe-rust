//! `SilverStripe\Forms\CurrencyField_Readonly` – a currency amount as text with a hidden input.

use super::currency_field::{strip_non_numeric, CURRENCY_SYMBOL};
use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::readonly_field::{self, ReadonlyField, READONLY_FIELD};
use crate::core::convert::raw2att;
use crate::php_ops::{float_cast_str, number_format};
use crate::php_serialize::PhpValue;
use crate::view::dbfield::raw2xml;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\CurrencyField_Readonly`.
pub const CURRENCY_FIELD_READONLY: &str = "SilverStripe\\Forms\\CurrencyField_Readonly";
const ANCESTRY: &[&str] = &[CURRENCY_FIELD_READONLY, READONLY_FIELD, form_field::FORM_FIELD];

/// `CurrencyField_Readonly`: a currency amount as text with a hidden input.
#[derive(Clone)]
pub struct CurrencyFieldReadonly {
    /// The parent class part (`ReadonlyField`); PHP inheritance is modelled by embedding.
    pub readonly_field: ReadonlyField,
}

impl CurrencyFieldReadonly {
    /// A `CurrencyField_Readonly` named `name`, without title or value.
    pub fn new(name: &str) -> CurrencyFieldReadonly {
        CurrencyFieldReadonly { readonly_field: ReadonlyField::parent(name, None) }
    }
}

/// `$symbol . number_format(preg_replace('/[^0-9.-]/', '', raw2xml($value)), 2)`
pub fn format_currency(value: &PhpValue) -> String {
    let val = raw2xml(&value.to_php_string());
    format!("{CURRENCY_SYMBOL}{}", number_format(float_cast_str(&strip_non_numeric(&val)), 2))
}

impl FormFieldTrait for CurrencyFieldReadonly {
    crate::form_field_boilerplate!(readonly_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// CurrencyField_Readonly::Field()
    fn field(&self, _r: &Renderer, _props: Props) -> String {
        let value = &self.readonly_field.form_field.value;
        let (val, val_for_input) = if value.truthy() {
            let val = format_currency(value);
            let input = raw2att(&val);
            (val, input)
        } else {
            (format!("<i>{CURRENCY_SYMBOL}0.00</i>"), String::new())
        };
        format!(
            "<span class=\"readonly {}\" id=\"{}\">{val}</span><input type=\"hidden\" name=\"{}\" value=\"{val_for_input}\" />",
            self.extra_class(),
            self.id(),
            self.readonly_field.form_field.name
        )
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    fn type_(&self) -> Option<String> {
        Some("readonly".into())
    }
    fn get_formatted_value(&self) -> PhpValue {
        readonly_field::get_formatted_value(self, None)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        readonly_field::get_schema_state_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        readonly_field::lookup(self, &self.readonly_field, name, args, r, readonly_field::get_formatted_value(self, Some(r)), readonly_field::value_is_html(self, false))
    }
}
