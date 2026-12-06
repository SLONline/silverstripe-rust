//! `SilverStripe\Forms\SelectionGroup` – radio buttons, each showing its own fields when selected
//! (SelectionGroup_Item children).

use std::rc::{Rc, Weak};

use super::composite_field::{self, CompositeField, COMPOSITE_FIELD};
use super::form::Form;
use super::form_field::{self, FieldRc, FormFieldTrait};
use crate::php_serialize::PhpValue;
use crate::view::html::HTML;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// PHP class name `SilverStripe\Forms\SelectionGroup`.
pub const SELECTION_GROUP: &str = "SilverStripe\\Forms\\SelectionGroup";
const ANCESTRY: &[&str] = &[SELECTION_GROUP, COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `SelectionGroup`: radio buttons, each showing its own fields when selected (SelectionGroup_Item children).
#[derive(Clone)]
pub struct SelectionGroup {
    /// The parent class part (`CompositeField`); PHP inheritance is modelled by embedding.
    pub composite_field: CompositeField,
}

impl SelectionGroup {
    /// SelectionGroup::__construct($name, $items, $value = null) with SelectionGroup_Item children (the legacy
    /// `key//title => field` format is converted by the caller)
    pub fn new(name: &str, items: Vec<FieldRc>, value: Option<PhpValue>) -> SelectionGroup {
        let mut g = SelectionGroup { composite_field: CompositeField::new(items) };
        if let Some(v) = value.filter(|v| !v.is_null()) {
            g.composite_field.form_field.value = v;
        }
        g.composite_field.form_field.name = name.into();
        g
    }

    /// SelectionGroup::FieldList(): the items customised with RadioButton, RadioLabel and Selected
    pub fn field_list(&self) -> Value {
        let mut out = vec![];
        let value = &self.composite_field.form_field.value;
        for (count, item) in self.composite_field.children.items().into_iter().enumerate() {
            let (radio, label, selected) = {
                let i = item.borrow();
                let checked = value.loose_eq(&i.get_value());
                let item_id = format!("{}_{}", self.id(), count + 1);
                let radio = HTML::create_tag(
                    "input",
                    &[
                        ("class", PhpValue::str("selector")),
                        ("type", PhpValue::str("radio")),
                        ("id", PhpValue::Str(item_id)),
                        ("name", PhpValue::Str(self.composite_field.form_field.name.clone())),
                        ("value", i.get_value()),
                        ("checked", PhpValue::Bool(checked)),
                        ("disabled", PhpValue::Bool(i.is_disabled())),
                    ],
                    None,
                );
                (radio, form_field::php_to_value(&i.title()), checked)
            };
            out.push(Value::Obj(Rc::new(Customised {
                extra: vec![("radiobutton", Value::html(radio)), ("radiolabel", label), ("selected", Value::Bool(selected))],
                inner: form_field::field_value(&item),
            })));
        }
        Value::List(Rc::new(out))
    }
}

/// `$item->customise($extra)`: the extra values first, then the item
struct Customised {
    extra: Vec<(&'static str, Value)>,
    inner: Value,
}

impl ViewData for Customised {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if let Some((_, v)) = self.extra.iter().find(|(k, _)| *k == name) {
            return Some(v.clone());
        }
        self.inner.call(name, args, r)
    }

    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if let Some((_, v)) = self.extra.iter().find(|(k, _)| *k == name) {
            return Some(v.clone());
        }
        self.inner.call_as(name, orig, args, r)
    }

    fn for_template(&self, r: &Renderer) -> String {
        self.inner.output(r)
    }
}

impl FormFieldTrait for SelectionGroup {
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
    fn get_name(&self) -> String {
        composite_field::get_name(self)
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
    /// SelectionGroup::hasData()
    fn has_data(&self) -> bool {
        true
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
            "fieldset" | "fieldlist" => Some(self.field_list()),
            _ => composite_field::lookup(self, name, args, r),
        }
    }
}
