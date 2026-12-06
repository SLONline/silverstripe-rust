//! `SilverStripe\ORM\FieldType\DBBoolean` – a `tinyint(1)` flag: boolean-like strings and 0/1 converted on
//! set, 0/1 written, a checkbox in forms and a Yes/No/Any dropdown in search forms.

use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use crate::forms::checkbox_field::CheckboxField;
use crate::forms::dropdown_field::DropdownField;
use crate::forms::form_field::{rc, FieldRc};
use crate::i18n::i18n::I18n;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::orm::data_object::DataObject;
use crate::php_serialize::{Key, PhpValue};
use crate::view::Engine;

/// DBBoolean::class
pub const DB_BOOLEAN: &str = "SilverStripe\\ORM\\FieldType\\DBBoolean";

/// `SilverStripe\ORM\FieldType\DBBoolean`: a boolean flag.
#[derive(Clone, Debug)]
pub struct DBBoolean {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
}

impl DBBoolean {
    /// __construct($name = null, $defaultVal = false)
    pub fn new(name: Option<&str>, default_val: PhpValue) -> DBBoolean {
        let mut f = DBBoolean { base: DBFieldBase::new(name) };
        f.set_default_value(default_val);
        f.init(vec![]);
        f
    }

    /// Nice(): Yes / No
    pub fn nice(&self) -> String {
        if self.base.value.truthy() {
            I18n::t(&format!("{DB_BOOLEAN}.YESANSWER"), Some("Yes"), &[])
        } else {
            I18n::t(&format!("{DB_BOOLEAN}.NOANSWER"), Some("No"), &[])
        }
    }

    /// NiceAsBoolean(): true / false
    pub fn nice_as_boolean(&self) -> String {
        if self.base.value.truthy() { "true" } else { "false" }.to_string()
    }
}

/// convertBooleanLikeValue() (private)
pub fn convert_boolean_like_value(value: PhpValue) -> PhpValue {
    if let PhpValue::Str(s) = &value {
        match s.to_lowercase().as_str() {
            "false" | "f" | "0" | "" => return PhpValue::Bool(false),
            "true" | "t" | "1" => return PhpValue::Bool(true),
            _ => {}
        }
    }
    match value {
        PhpValue::Int(0) => PhpValue::Bool(false),
        PhpValue::Int(1) => PhpValue::Bool(true),
        v => v,
    }
}

impl DBFieldTrait for DBBoolean {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_BOOLEAN
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_BOOLEAN, DB_FIELD].contains(&class)
    }

    /// requireField()
    fn require_field(&self, sm: &mut dyn DBSchemaManager) {
        let spec = self.get_field_spec(sm).unwrap();
        sm.require_field(&self.get_table().unwrap_or_default(), &self.get_name(), &spec);
    }

    /// getFieldSpec(): `tinyint(1)` with the default as an int
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        let default = Some(PhpValue::Int(self.get_default_value().to_int()));
        Some(FieldSpec::Arr { ty: "boolean".into(), parts: Parts { datatype: "tinyint".into(), precision: Some("1".into()), default, ..Default::default() }, generated: None })
    }

    /// setDefaultValue(): stored as 0 / 1
    fn set_default_value(&mut self, default_value: PhpValue) {
        self.base.default_value = PhpValue::Int(convert_boolean_like_value(default_value).to_int());
    }

    /// setValue(): boolean-like values converted
    fn set_value(&mut self, value: PhpValue, _record: Option<Record>, _mark_changed: bool) {
        self.base.value = convert_boolean_like_value(value);
    }

    /// saveInto(): a RuntimeException for a nameless field
    fn save_into(&self, model: &mut DataObject) -> Result<(), String> {
        let name = self.base.name.clone().unwrap_or_default();
        if name.is_empty() || name == "0" {
            return Err(format!("RuntimeException: DBField::saveInto() Called on a nameless '{DB_BOOLEAN}' object"));
        }
        model.set_field(&name, self.base.value.clone());
        Ok(())
    }

    /// scaffoldFormField(): a CheckboxField
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(CheckboxField::new(&self.get_name(), title, PhpValue::Null)))
    }

    /// scaffoldSearchField(): Any / Yes / No
    fn scaffold_search_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        let any_text = I18n::t(&format!("{DB_BOOLEAN}.ANY"), Some("Any"), &[]);
        let source = PhpValue::Array(vec![
            (Key::Str(String::new()), PhpValue::Str(any_text.clone())),
            (Key::Int(1), PhpValue::Str(I18n::t(&format!("{DB_BOOLEAN}.YESANSWER"), Some("Yes"), &[]))),
            (Key::Int(0), PhpValue::Str(I18n::t(&format!("{DB_BOOLEAN}.NOANSWER"), Some("No"), &[]))),
        ]);
        let mut f = DropdownField::new(&self.get_name(), title, source, PhpValue::Null);
        f.single_select_field.set_empty_string(&any_text);
        Some(rc(f))
    }

    /// nullValue()
    fn null_value(&self) -> PhpValue {
        PhpValue::Int(0)
    }

    /// prepValueForDB(): a tiny int no matter what
    fn prep_value_for_db(&self, value: &PhpValue) -> PhpValue {
        PhpValue::Int(convert_boolean_like_value(value.clone()).truthy() as i64)
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        Some(match method {
            "nice" => PhpValue::Str(self.nice()),
            "niceasboolean" => PhpValue::Str(self.nice_as_boolean()),
            _ => return super::db_field::parent::call(self, method, args),
        })
    }
}
