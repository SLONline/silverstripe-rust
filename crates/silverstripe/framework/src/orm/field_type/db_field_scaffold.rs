//! DBField::scaffoldFormField() – which form field class each DBField type scaffolds.

use super::db_field::{DBField, FieldClass};
use super::db_field_validation::YEAR_MIN;
use crate::forms::checkbox_field::CheckboxField;
use crate::forms::checkbox_set_field::CheckboxSetField;
use crate::forms::currency_field::CurrencyField;
use crate::forms::date_field::DateField;
use crate::forms::datetime_field::DatetimeField;
use crate::forms::dropdown_field::DropdownField;
use crate::forms::email_field::EmailField;
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::html_editor::html_editor_field::HTMLEditorField;
use crate::forms::nullable_field::NullableField;
use crate::forms::numeric_field::NumericField;
use crate::forms::text_field::TextField;
use crate::forms::textarea_field::TextareaField;
use crate::forms::time_field::TimeField;
use crate::forms::url_field::UrlField;
use crate::php_serialize::{Key, PhpValue};
use crate::view::Engine;

const FORMS: &str = "SilverStripe\\Forms\\";

impl DBField {
    /// get_class($field->scaffoldFormField()); DBPrimaryKey / DBForeignKey (without an object) scaffold nothing
    pub fn scaffold_form_field_class(&self) -> Option<String> {
        let class = match &self.class {
            FieldClass::PrimaryKey | FieldClass::ForeignKey => return None,
            FieldClass::Int | FieldClass::BigInt | FieldClass::Decimal | FieldClass::Percentage | FieldClass::Float | FieldClass::Double => "NumericField",
            FieldClass::Currency => "CurrencyField",
            FieldClass::Year | FieldClass::Enum(_) => "DropdownField",
            FieldClass::Boolean => "CheckboxField",
            FieldClass::Varchar(_) | FieldClass::ClassName => "TextField",
            FieldClass::Email => "EmailField",
            FieldClass::Url => "UrlField",
            FieldClass::Ip | FieldClass::Locale => "TextField",
            FieldClass::MultiEnum(_) => "CheckboxSetField",
            FieldClass::Text => "TextareaField",
            FieldClass::HTMLText | FieldClass::HTMLVarchar(_) => "HTMLEditor\\HTMLEditorField",
            FieldClass::Datetime => "DatetimeField",
            FieldClass::Date => "DateField",
            FieldClass::Time => "TimeField",
            FieldClass::Other(_) => "TextField",
        };
        Some(format!("{FORMS}{class}"))
    }
}

impl DBField {
    /// DBVarchar::getSize() (DBLocale: 16, other strings: 255 unless the spec gives one)
    fn varchar_size(&self) -> i64 {
        match &self.class {
            FieldClass::Varchar(n) | FieldClass::HTMLVarchar(n) => *n as i64,
            c => self.args.split(',').next().and_then(|a| a.trim().parse().ok()).filter(|n: &i64| *n != 0).unwrap_or(if matches!(c, FieldClass::Locale) { 16 } else { 255 }),
        }
    }

    /// DBField::scaffoldFormField($title): the form field instance of the type (the FormScaffolder
    /// sets its title afterwards); the foreign keys are scaffolded by the FormScaffolder (they need
    /// the record), composite and primary keys scaffold nothing
    pub fn scaffold_form_field(&self, title: Option<PhpValue>, e: &Engine) -> Option<FieldRc> {
        let name = self.name.as_str();
        // DBEnum::formField(): an empty title is the field's name
        let enum_title = || Some(title.clone().filter(|t| t.truthy()).unwrap_or_else(|| PhpValue::str(name)));
        let nullable = |f: FieldRc| -> FieldRc {
            // DBString: an empty string is not null unless nullifyEmpty
            if self.nullify_empty { f } else { rc(NullableField::new(f, None, &e.i18n)) }
        };
        Some(match &self.class {
            FieldClass::PrimaryKey | FieldClass::ForeignKey => return None,
            FieldClass::Int | FieldClass::BigInt => rc(NumericField::new(name, title, PhpValue::Null, None)),
            FieldClass::Decimal | FieldClass::Percentage => {
                let mut f = NumericField::new(name, title, PhpValue::Null, None);
                f.scale = Some(self.decimal_sizes().1);
                rc(f)
            }
            FieldClass::Float | FieldClass::Double => {
                let mut f = NumericField::new(name, title, PhpValue::Null, None);
                f.scale = None;
                rc(f)
            }
            FieldClass::Currency => rc(CurrencyField::new(name, title, PhpValue::str(""), None)),
            FieldClass::Year => {
                let start = { use chrono::Datelike; chrono::Local::now().year() as i64 };
                let years = (YEAR_MIN..=start).rev().map(|y| (Key::Int(y), PhpValue::Int(y))).collect();
                rc(DropdownField::new(name, title, PhpValue::Array(years), PhpValue::Null))
            }
            FieldClass::Enum(values) => rc(DropdownField::new(name, enum_title(), value_key(values), PhpValue::str(""))),
            FieldClass::MultiEnum(values) => rc(CheckboxSetField::new(name, enum_title(), value_key(values), PhpValue::str(""))),
            FieldClass::Boolean => rc(CheckboxField::new(name, title, PhpValue::Null)),
            FieldClass::Varchar(_) | FieldClass::Ip | FieldClass::Locale => {
                nullable(rc(TextField::new(name, title, PhpValue::str(""), Some(self.varchar_size()))))
            }
            FieldClass::Email => rc(EmailField::new(name, title, PhpValue::str(""), Some(self.varchar_size()))),
            FieldClass::Url => rc(UrlField::new(name, title, PhpValue::str(""), Some(self.varchar_size()))),
            FieldClass::Text => nullable(rc(TextareaField::new(name, title, PhpValue::Null))),
            FieldClass::HTMLText | FieldClass::HTMLVarchar(_) => rc(HTMLEditorField::new(name, title, PhpValue::Null, None)),
            FieldClass::Datetime => {
                let mut f = DatetimeField::new(name, title, PhpValue::Null);
                let format = f.get_datetime_format();
                f.text_field.form_field.set_attribute("placeholder", PhpValue::Str(format));
                rc(f)
            }
            FieldClass::Date => {
                let mut f = DateField::new(name, title, PhpValue::Null);
                f.html5 = true;
                rc(f)
            }
            FieldClass::Time => rc(TimeField::new(name, title, PhpValue::Null)),
            FieldClass::ClassName | FieldClass::Other(_) => rc(TextField::new(name, title, PhpValue::str(""), None)),
        })
    }
}

/// ArrayLib::valuekey()
fn value_key(values: &[String]) -> PhpValue {
    PhpValue::Array(values.iter().map(|v| (Key::from_str(v), PhpValue::str(v))).collect())
}
