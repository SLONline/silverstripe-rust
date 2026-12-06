//! `SilverStripe\Forms\ReadonlyField` – shows a value as read-only text (the readonly transformation of most
//! fields).

use super::form_field::{self, FieldRc, FormField, FormFieldTrait};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\ReadonlyField`.
pub const READONLY_FIELD: &str = "SilverStripe\\Forms\\ReadonlyField";
const ANCESTRY: &[&str] = &[READONLY_FIELD, form_field::FORM_FIELD];

/// `ReadonlyField`: shows a value as read-only text (the readonly transformation of most fields).
#[derive(Clone)]
pub struct ReadonlyField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$includeHiddenField`: also render a hidden input with the value.
    pub include_hidden_field: bool,
}

impl ReadonlyField {
    /// FormField::__construct($name, $title = null, $value = null) with `$readonly = true`
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> ReadonlyField {
        let mut f = ReadonlyField::parent(name, title);
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// the ReadonlyField part of a subclass
    pub fn parent(name: &str, title: Option<PhpValue>) -> ReadonlyField {
        let mut form_field = FormField::new(name, title);
        form_field.readonly = true;
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_TEXT.into());
        ReadonlyField { form_field, include_hidden_field: false }
    }
}

/// ReadonlyField::getFormattedValue(): the value, or `<i>('none')</i>`
pub fn get_formatted_value(this: &dyn FormFieldTrait, r: Option<&Renderer>) -> PhpValue {
    let value = this.data_value();
    if value.truthy() {
        return value;
    }
    let label = match r {
        Some(r) => r.engine.i18n.t("SilverStripe\\Forms\\FormField.NONE", "none", &[]),
        None => "none".into(),
    };
    PhpValue::Str(format!("<i>('{label}')</i>"))
}

/// ReadonlyField::getValueCast(): HTMLFragment for an empty value, else the `FormattedValue` casting
pub fn value_is_html(this: &dyn FormFieldTrait, formatted_value_html: bool) -> bool {
    !this.data_value().truthy() || formatted_value_html
}

/// template lookups of ReadonlyField; `formatted` is the class's getFormattedValue(), `html` its value cast
pub fn lookup(this: &dyn FormFieldTrait, rf: &ReadonlyField, name: &str, args: &[Value], r: &Renderer, formatted: PhpValue, html: bool) -> Option<Value> {
    match name {
        "formattedvalue" | "getformattedvalue" => {
            let v = formatted.to_php_string();
            Some(if html { Value::html(v) } else { Value::text(v) })
        }
        "includehiddenfield" | "getincludehiddenfield" => Some(Value::Bool(rf.include_hidden_field)),
        _ => form_field::lookup(this, name, args, r),
    }
}

/// ReadonlyField::getSchemaStateDefaults(): the data value as the state value
pub fn get_schema_state_defaults(this: &dyn FormFieldTrait) -> PhpValue {
    let mut state = form_field::get_schema_state_defaults(this);
    state.set("value", this.data_value());
    state
}

impl FormFieldTrait for ReadonlyField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// ReadonlyField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    /// ReadonlyField::Type()
    fn type_(&self) -> Option<String> {
        Some("readonly".into())
    }
    fn get_formatted_value(&self) -> PhpValue {
        get_formatted_value(self, None)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        get_schema_state_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        lookup(self, self, name, args, r, get_formatted_value(self, Some(r)), value_is_html(self, false))
    }
}
