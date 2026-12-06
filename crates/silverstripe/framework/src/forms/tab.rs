//! `SilverStripe\Forms\Tab` – one tab of a TabSet.

use std::rc::Weak;

use super::composite_field::{self, CompositeField, COMPOSITE_FIELD};
use super::form::Form;
use super::form_field::{self, FieldRc, FieldWeak, FormFieldTrait};
use crate::core::convert::raw2htmlid;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\Tab`.
pub const TAB: &str = "SilverStripe\\Forms\\Tab";
const ANCESTRY: &[&str] = &[TAB, COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `Tab`: one tab of a TabSet.
#[derive(Clone)]
pub struct Tab {
    /// The parent class part (`CompositeField`); PHP inheritance is modelled by embedding.
    pub composite_field: CompositeField,
    /// `$tabSet`: the TabSet that contains this tab (weak).
    pub tab_set: Option<FieldWeak>,
    /// `$id`: the tab's HTML ID.
    pub id: String,
    /// `$icon`: identifier of the tab's icon, if the frontend supports it.
    pub icon: String,
}

impl Tab {
    /// Tab::__construct($name, $titleOrField = null, ...$fields)
    pub fn new(name: &str, title: Option<&str>, fields: Vec<FieldRc>) -> Tab {
        let mut composite_field = CompositeField::new(fields);
        composite_field.form_field.schema_component = Some("TabItem".into());
        let mut tab = Tab { composite_field, tab_set: None, id: String::new(), icon: String::new() };
        tab.set_name(name);
        let title = match title {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => form_field::name_to_label(name),
        };
        tab.composite_field.form_field.title = PhpValue::Str(title);
        tab
    }

    /// Tab::setID()
    pub fn set_id(&mut self, id: &str) {
        self.id = id.into();
    }
}

impl FormFieldTrait for Tab {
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
    /// Tab::setName()
    fn set_name(&mut self, name: &str) {
        if self.id == raw2htmlid(&self.composite_field.form_field.name) {
            self.set_id(&raw2htmlid(name));
        }
        self.composite_field.form_field.name = name.into();
    }
    fn get_name(&self) -> String {
        composite_field::get_name(self)
    }
    /// Tab::ID()
    fn id(&self) -> String {
        match self.tab_set.as_ref().and_then(Weak::upgrade) {
            Some(ts) => format!("{}_{}", ts.borrow().id(), self.id),
            None => self.id.clone(),
        }
    }
    /// Tab::extraClass()
    fn extra_class(&self) -> String {
        self.composite_field.form_field.extra_classes.join(" ")
    }
    /// Tab::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        self.composite_field.form_field.attributes.merge(&PhpValue::assoc(vec![
            ("id", PhpValue::Str(self.id())),
            ("class", PhpValue::Str(format!("tab {}", self.extra_class()))),
        ]))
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
    fn get_schema_data_defaults(&self) -> PhpValue {
        composite_field::get_schema_data_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "fields" => Some(self.composite_field.children.to_value()),
            "icon" | "geticon" => Some(Value::text(self.icon.as_str())),
            _ => composite_field::lookup(self, name, args, r),
        }
    }
}
