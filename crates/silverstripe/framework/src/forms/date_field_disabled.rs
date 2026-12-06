//! `SilverStripe\Forms\DateField_Disabled` – a date shown as text with "(today)" or how long ago it was.

use super::date_field::{self, tidy_internal, DateField, DATE_FIELD};
use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::text_field::TEXT_FIELD;
use crate::php_serialize::PhpValue;
use crate::view::dbfield::{date_method, now, parse_date, raw2xml};
use crate::view::render::Renderer;

/// PHP class name `SilverStripe\Forms\DateField_Disabled`.
pub const DATE_FIELD_DISABLED: &str = "SilverStripe\\Forms\\DateField_Disabled";
const ANCESTRY: &[&str] = &[DATE_FIELD_DISABLED, DATE_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// `DateField_Disabled`: a date shown as text with "(today)" or how long ago it was.
#[derive(Clone)]
pub struct DateFieldDisabled {
    /// `getHTML5()` is always false: `date_field.html5` is false
    pub date_field: DateField,
}

impl DateFieldDisabled {
    /// DateField::__construct($name) with `$disabled = true`
    pub fn new(name: &str) -> DateFieldDisabled {
        let mut date_field = DateField::new(name, None, PhpValue::str(""));
        date_field.text_field.form_field.disabled = true;
        date_field.html5 = false;
        DateFieldDisabled { date_field }
    }
}

impl FormFieldTrait for DateFieldDisabled {
    crate::form_field_boilerplate!(date_field.text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// DateField_Disabled::Field()
    fn field(&self, r: &Renderer, _props: Props) -> String {
        let t = &r.engine.i18n;
        let mut display_value = format!("<i>({})</i>", t.t("SilverStripe\\Forms\\DateField.NOTSET", "not set", &[]));
        let value = self.data_value();
        if value.truthy() {
            let value = tidy_internal(&value, true);
            if let Some(d) = value.and_then(|v| parse_date(&v.to_php_string())) {
                let (format_is_today, info) = if d.date() == now().date() {
                    (true, t.t("SilverStripe\\Forms\\DateField.TODAY", "today", &[]))
                } else {
                    (false, date_method(&d, false, "ago", &[], r).map(|v| v.raw(r)).unwrap_or_default())
                };
                let formatted = self.get_formatted_value().to_php_string();
                display_value = raw2xml(&if format_is_today { format!("{formatted} ({info})") } else { format!("{formatted}, {info}") });
            }
        }
        format!("<span class=\"readonly\" id=\"{}\">{display_value}</span>", self.id())
    }
    fn set_submitted_value(&mut self, value: PhpValue) {
        date_field::set_submitted_value(&mut self.date_field, value)
    }
    fn set_value(&mut self, value: PhpValue) {
        self.date_field.text_field.form_field.value = tidy_internal(&value, false).unwrap_or(PhpValue::Null);
    }
    fn get_formatted_value(&self) -> PhpValue {
        self.date_field.internal_to_frontend_value(&self.date_field.text_field.form_field.value).into()
    }
    fn get_value_for_validation(&self) -> PhpValue {
        date_field::get_value_for_validation(self, &self.date_field)
    }
    /// DateField_Disabled::Type()
    fn type_(&self) -> Option<String> {
        Some(format!("date_disabled readonly {}", date_field::type_()))
    }
    fn get_attributes(&self) -> PhpValue {
        date_field::get_attributes(self, &self.date_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        date_field::get_schema_data_defaults(self, &self.date_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        date_field::get_schema_validation(self, &self.date_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        date_field::validator_arg(&self.date_field, method)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        date_field::perform_readonly_transformation(self, &self.date_field)
    }
}
