//! `SilverStripe\Forms\FieldGroup` – a CompositeField whose fields are shown side by side with one title.

use std::rc::Weak;

use super::composite_field::{self, CompositeField, COMPOSITE_FIELD};
use super::form::Form;
use super::form_field::{self, FieldRc, FormFieldTrait};
use crate::forms::validation::CAST_HTML;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\FieldGroup`.
pub const FIELD_GROUP: &str = "SilverStripe\\Forms\\FieldGroup";
const ANCESTRY: &[&str] = &[FIELD_GROUP, COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `FieldGroup`: a CompositeField whose fields are shown side by side with one title.
#[derive(Clone)]
pub struct FieldGroup {
    /// The parent class part (`CompositeField`); PHP inheritance is modelled by embedding.
    pub composite_field: CompositeField,
    /// `$zebra`: the zebra-striping class set by `setZebra()` (`odd` or `even`).
    pub zebra: Option<String>,
}

impl FieldGroup {
    /// FieldGroup::__construct($titleOrField = null, ...$otherFields) – a string first argument is the title
    pub fn new(title: Option<&str>, fields: Vec<FieldRc>) -> FieldGroup {
        let mut composite_field = CompositeField::new(fields);
        composite_field.form_field.schema_component = Some("FieldGroup".into());
        if let Some(t) = title.filter(|t| PhpValue::str(*t).truthy()) {
            composite_field.form_field.title = PhpValue::str(t);
        }
        FieldGroup { composite_field, zebra: None }
    }

    /// FieldGroup::setZebra() (other values are a PHP warning and are ignored)
    pub fn set_zebra(&mut self, zebra: &str) {
        if zebra == "odd" || zebra == "even" {
            self.zebra = Some(zebra.into());
        }
    }

    /// CompositeField::collateDataFields($list) over the children
    fn data_fields(&self) -> Vec<FieldRc> {
        collate_data_fields(&self.composite_field, false)
    }

    /// FieldGroup::getMessage(): the subfields' messages joined with ", "
    pub fn get_message(&self) -> Option<String> {
        let mut messages = vec![];
        for f in self.data_fields() {
            let b = f.borrow();
            let m = &b.base().message;
            let message = m.get_message();
            if message.is_empty() {
                continue;
            }
            let message = if m.is_html() { message } else { form_field::htmlspecialchars(&message) };
            if message.is_empty() || message == "0" {
                continue;
            }
            messages.push(message.trim_end_matches('.').to_string());
        }
        if messages.is_empty() {
            return None;
        }
        Some(format!("{}.", messages.join(", ")))
    }

    /// FieldGroup::getMessageType(): the first subfield's message type
    pub fn get_message_type(&self) -> Option<String> {
        self.data_fields().iter().map(|f| f.borrow().base().message.get_message_type().to_string()).find(|t| !t.is_empty() && t != "0")
    }
}

/// CompositeField::collateDataFields($list, $saveableOnly)
pub fn collate_data_fields(c: &CompositeField, saveable_only: bool) -> Vec<FieldRc> {
    let mut list: Vec<(String, FieldRc)> = vec![];
    fn walk(c: &CompositeField, saveable_only: bool, list: &mut Vec<(String, FieldRc)>) {
        for field in c.children.items() {
            let b = field.borrow();
            if let Some(sub) = b.as_composite() {
                walk(sub, saveable_only, list);
            }
            let included = if saveable_only { b.has_data() && !b.is_readonly() && !b.is_disabled() } else { b.has_data() };
            if included {
                let name = b.get_name();
                if !name.is_empty() && name != "0" && !list.iter().any(|(n, _)| *n == name) {
                    list.push((name, field.clone()));
                }
            }
        }
    }
    walk(c, saveable_only, &mut list);
    list.into_iter().map(|(_, f)| f).collect()
}

impl FormFieldTrait for FieldGroup {
    crate::form_field_boilerplate!(composite_field.form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        composite_field::perform_readonly_transformation(self)
    }
    fn perform_disabled_transformation(&self) -> FieldRc {
        composite_field::perform_disabled_transformation(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn after_construct(&self) -> fn(&FieldRc) {
        composite_field::after_construct
    }
    fn as_composite(&self) -> Option<&CompositeField> {
        Some(&self.composite_field)
    }
    fn as_composite_mut(&mut self) -> Option<&mut CompositeField> {
        Some(&mut self.composite_field)
    }
    /// FieldGroup::getName()
    fn get_name(&self) -> String {
        let b = &self.composite_field.form_field;
        if !b.name.is_empty() && b.name != "0" {
            return b.name.clone();
        }
        if !b.title.truthy() {
            return composite_field::get_name(self);
        }
        b.title.to_php_string().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
    }
    fn extra_class(&self) -> String {
        composite_field::extra_class(self)
    }
    fn get_attributes(&self) -> PhpValue {
        composite_field::get_attributes(self)
    }
    fn is_composite(&self) -> bool {
        true
    }
    fn has_data(&self) -> bool {
        false
    }
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        composite_field::set_form_children(&mut self.composite_field, form)
    }
    fn set_disabled(&mut self, disabled: bool) {
        composite_field::set_disabled(&mut self.composite_field, disabled)
    }
    fn set_readonly(&mut self, readonly: bool) {
        composite_field::set_readonly(&mut self.composite_field, readonly)
    }
    fn message_text(&self) -> String {
        self.get_message().unwrap_or_default()
    }
    fn message_type(&self) -> String {
        self.get_message_type().unwrap_or_default()
    }
    fn get_value_for_validation(&self) -> PhpValue {
        PhpValue::Null
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        composite_field::get_schema_data_defaults(self)
    }
    /// FormField::getSchemaStateDefaults() with FieldGroup's getMessage() / getMessageType() / html cast
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut d = form_field::get_schema_state_defaults(self);
        let message = match self.get_message() {
            Some(m) => PhpValue::assoc(vec![
                ("value", PhpValue::assoc(vec![("html", PhpValue::Str(m))])),
                ("type", self.get_message_type().map(PhpValue::Str).unwrap_or(PhpValue::Null)),
            ]),
            None => PhpValue::Null,
        };
        d.set("message", message);
        d
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        Some(match name {
            "zebra" | "getzebra" => self.zebra.as_deref().map(Value::text).unwrap_or(Value::Null),
            "message" | "getmessage" => self.get_message().map(Value::html).unwrap_or(Value::Null),
            "messagetype" | "getmessagetype" => self.get_message_type().map(Value::text).unwrap_or(Value::Null),
            "messagecast" | "getmessagecast" => Value::text(CAST_HTML),
            _ => return composite_field::lookup(self, name, args, r),
        })
    }
}
