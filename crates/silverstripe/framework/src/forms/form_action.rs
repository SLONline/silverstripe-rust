//! `SilverStripe\Forms\FormAction` – a submit button (`action_<name>`).

use super::form_field::{self, FormField, FormFieldTrait, Props, FieldRc};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// `FormAction::class`.
pub const FORM_ACTION: &str = "SilverStripe\\Forms\\FormAction";
const ANCESTRY: &[&str] = &[FORM_ACTION, form_field::FORM_FIELD];

#[derive(Clone)]
/// `SilverStripe\Forms\FormAction`: a submit button of a form.
pub struct FormAction {
    /// The FormField parent; its name is `action_<action>`.
    pub form_field: FormField,
    /// `$action`: the full field name (`action_<name>`); see `action_name()`.
    pub action: String,
    /// `$icon`: the icon name of the button.
    pub icon: Option<String>,
    /// `$useButtonTag`: render a `<button>` instead of an `<input>`.
    pub use_button_tag: bool,
    /// `$buttonContent`: the HTML content of a `<button>` (instead of the title).
    pub button_content: Option<String>,
    /// `$validationExempt`: submitting with this action skips validation.
    pub validation_exempt: bool,
}

impl FormAction {
    /// FormAction::__construct($action, $title = "")
    pub fn new(action: &str, title: &str) -> FormAction {
        let action = format!("action_{action}");
        let mut form_field = FormField::new(&action, Some(PhpValue::str(title)));
        form_field.schema_component = Some("FormAction".into());
        FormAction { form_field, action, icon: None, use_button_tag: false, button_content: None, validation_exempt: false }
    }

    /// FormAction::actionName()
    pub fn action_name(&self) -> String {
        self.form_field.name.get(7..).unwrap_or("").to_string()
    }
}

impl FormFieldTrait for FormAction {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// FormAction::Type()
    fn type_(&self) -> Option<String> {
        Some("action".into())
    }
    /// FormAction::getInputType()
    fn get_input_type(&self) -> String {
        if let Some(t) = self.form_field.attributes.get("type") {
            return t.to_php_string();
        }
        if self.form_field.attributes.get("src").is_some() { "image".into() } else { "submit".into() }
    }
    /// FormAction::Field()
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        let desc = self.form_field.description.as_deref().filter(|d| !d.is_empty() && *d != "0");
        let title = match desc {
            Some(d) if !self.use_button_tag => Value::text(d),
            _ => form_field::php_to_value(&self.title()),
        };
        props.insert("Name".into(), Value::text(self.action.as_str()));
        props.insert("Title".into(), title);
        props.insert("UseButtonTag".into(), Value::Bool(self.use_button_tag));
        form_field::field(self, r, props)
    }
    /// FormAction::FieldHolder()
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
    /// FormAction::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let mut attributes = form_field::get_attributes(self).merge(&PhpValue::assoc(vec![
            ("disabled", PhpValue::Bool(self.is_readonly() || self.is_disabled())),
            ("value", self.title()),
            ("type", PhpValue::Str(self.get_input_type())),
        ]));
        if let Some(d) = self.form_field.description.as_deref().filter(|d| !d.is_empty() && *d != "0") {
            attributes.set("title", PhpValue::str(d));
        }
        attributes
    }
    /// FormAction::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut defaults = form_field::get_schema_data_defaults(self);
        defaults.get_mut("attributes").unwrap().set("type", PhpValue::str(if self.use_button_tag { "button" } else { "submit" }));
        defaults.get_mut("data").unwrap().set("icon", self.icon.clone().into());
        defaults
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "usebuttontag" | "getusebuttontag" => Some(Value::Bool(self.use_button_tag)),
            "buttoncontent" | "getbuttoncontent" => Some(match &self.button_content {
                Some(c) => Value::html(c.as_str()),
                None => Value::Null,
            }),
            "icon" | "geticon" => Some(self.icon.as_deref().map(Value::text).unwrap_or(Value::Null)),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}
