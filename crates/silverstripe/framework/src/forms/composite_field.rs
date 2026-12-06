//! `SilverStripe\Forms\CompositeField` (with FieldSetTrait) – a field that contains other fields.
//!
//! Methods that work on the children list and need the composite's handle (push, insertBefore …) are free
//! functions taking the composite's [`FieldRc`]; TabSet hooks into them with
//! [`FormFieldTrait::before_insert_child`].

use std::rc::Weak;

use super::field_list::FieldList;
use super::form::Form;
use super::form_field::{self, FieldRc, FormField, FormFieldTrait, Props};
use super::tab::Tab;
use super::tab_set::TabSet;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\CompositeField`.
pub const COMPOSITE_FIELD: &str = "SilverStripe\\Forms\\CompositeField";
const ANCESTRY: &[&str] = &[COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `CompositeField`: a field that contains other fields.
#[derive(Clone)]
pub struct CompositeField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// The child fields (`$children`).
    pub children: FieldList,
    /// `$columnCount`: the number of columns the children are laid out in (None: not set).
    pub column_count: Option<i64>,
    /// FieldSetTrait
    pub tag: String,
    /// FieldSetTrait `$legend`: the `<legend>` text when `tag` is `fieldset`.
    pub legend: Option<String>,
    /// `protected $readonly` of CompositeField is null until setReadonly()
    pub readonly_set: bool,
}

impl CompositeField {
    /// CompositeField::__construct($children)
    pub fn new(children: Vec<FieldRc>) -> CompositeField {
        let mut form_field = FormField::new("", Some(PhpValue::Bool(false)));
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_STRUCTURAL.into());
        form_field.schema_component = Some("CompositeField".into());
        CompositeField { form_field, children: FieldList::new(children), column_count: None, tag: "div".into(), legend: None, readonly_set: false }
    }

    /// CompositeField::setChildren() (container link is set by after_construct / set_children)
    pub fn set_children_list(&mut self, children: FieldList) {
        self.children = children;
    }
}

impl FormFieldTrait for CompositeField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self)
    }
    fn perform_disabled_transformation(&self) -> FieldRc {
        perform_disabled_transformation(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn after_construct(&self) -> fn(&FieldRc) {
        after_construct
    }
    fn as_composite(&self) -> Option<&CompositeField> {
        Some(self)
    }
    fn as_composite_mut(&mut self) -> Option<&mut CompositeField> {
        Some(self)
    }
    fn get_name(&self) -> String {
        get_name(self)
    }
    fn extra_class(&self) -> String {
        extra_class(self)
    }
    fn get_attributes(&self) -> PhpValue {
        get_attributes(self)
    }
    fn is_composite(&self) -> bool {
        true
    }
    fn has_data(&self) -> bool {
        false
    }
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        set_form_children(self, form)
    }
    fn set_disabled(&mut self, disabled: bool) {
        set_disabled(self, disabled)
    }
    fn set_readonly(&mut self, readonly: bool) {
        set_readonly(self, readonly)
    }
    fn get_value_for_validation(&self) -> PhpValue {
        PhpValue::Null
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        get_schema_data_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        lookup(self, name, args, r)
    }
}

fn composite(this: &dyn FormFieldTrait) -> &CompositeField {
    this.as_composite().expect("not a CompositeField")
}

/// CompositeField::setChildren($children) → `$children->setContainerField($this)`
pub fn after_construct(rc: &FieldRc) {
    let children = rc.borrow().as_composite().map(|c| c.children.clone());
    if let Some(c) = children {
        c.set_container_field(Some(std::rc::Rc::downgrade(rc)));
    }
}

/// CompositeField::setChildren() on an existing composite
pub fn set_children(rc: &FieldRc, children: FieldList) {
    if let Some(c) = rc.borrow_mut().as_composite_mut() {
        c.children = children.clone();
    }
    children.set_container_field(Some(std::rc::Rc::downgrade(rc)));
}

/// CompositeField::getName()
pub fn get_name(this: &dyn FormFieldTrait) -> String {
    let name = &this.base().name;
    if !name.is_empty() && name != "0" {
        return name.clone();
    }
    let mut composite_title = String::new();
    let mut count = 0;
    for sub in composite(this).children.items() {
        let n = sub.borrow().get_name();
        composite_title.push_str(&n);
        if !n.is_empty() && n != "0" {
            count += 1;
        }
    }
    if count == 1 {
        composite_title.push_str("Group");
    }
    composite_title.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// CompositeField::extraClass()
pub fn extra_class(this: &dyn FormFieldTrait) -> String {
    let mut classes = vec!["field".to_string(), "CompositeField".to_string(), form_field::extra_class(this)];
    if composite(this).column_count.is_some_and(|c| c != 0) {
        classes.push("multicolumn".into());
    }
    classes.join(" ")
}

/// CompositeField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait) -> PhpValue {
    let c = composite(this);
    form_field::get_attributes(this).merge(&PhpValue::assoc(vec![
        ("tabindex", PhpValue::Null),
        ("type", PhpValue::Null),
        ("value", PhpValue::Null),
        ("title", if c.tag == "fieldset" { PhpValue::Null } else { c.legend.clone().into() }),
    ]))
}

/// CompositeField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait) -> PhpValue {
    let mut defaults = form_field::get_schema_data_defaults(this);
    let c = composite(this);
    if c.children.count() > 0 {
        let child_schema: Vec<PhpValue> = c.children.items().iter().map(|ch| ch.borrow().as_dyn().get_schema_data()).collect();
        defaults.set("children", PhpValue::list(child_schema));
    }
    if !c.readonly_set {
        defaults.set("readOnly", PhpValue::Null);
    }
    let data = defaults.get_mut("data").unwrap();
    data.set("tag", PhpValue::str(c.tag.as_str()));
    data.set("legend", c.legend.clone().into());
    data.set(
        "inherited",
        PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("fieldholder", PhpValue::str("small"))]))]),
    );
    defaults
}


/// CompositeField::setForm()
pub fn set_form_children(c: &mut CompositeField, form: Option<Weak<Form>>) {
    for f in c.children.items() {
        f.borrow_mut().set_form(form.clone());
    }
    c.form_field.form = form;
}

/// CompositeField::setDisabled()
pub fn set_disabled(c: &mut CompositeField, disabled: bool) {
    c.form_field.disabled = disabled;
    for f in c.children.items() {
        f.borrow_mut().set_disabled(disabled);
    }
}

/// CompositeField::setReadonly()
pub fn set_readonly(c: &mut CompositeField, readonly: bool) {
    c.readonly_set = true;
    c.form_field.readonly = readonly;
    for f in c.children.items() {
        f.borrow_mut().set_readonly(readonly);
    }
}

/// template lookups of CompositeField
pub fn lookup(this: &dyn FormFieldTrait, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let c = composite(this);
    Some(match name {
        "fieldlist" | "getchildren" | "children" => c.children.to_value(),
        "columncount" | "getcolumncount" => c.column_count.map(Value::Int).unwrap_or(Value::Null),
        "tag" | "gettag" => Value::text(c.tag.as_str()),
        "legend" | "getlegend" => match &c.legend {
            Some(l) => Value::text(l.as_str()),
            None => Value::Null,
        },
        "isreadonly" => Value::Bool(this.base().readonly),
        _ => return form_field::lookup(this, name, args, r),
    })
}

/// `$child->id` – the protected id property of Tab and TabSet (other fields have none)
pub fn tab_id_property(f: &dyn FormFieldTrait) -> Option<String> {
    if let Some(t) = f.downcast_ref::<Tab>() {
        return Some(t.id.clone());
    }
    f.downcast_ref::<TabSet>().map(|t| t.id.clone())
}

fn children_of(rc: &FieldRc) -> FieldList {
    rc.borrow().as_composite().expect("not a CompositeField").children.clone()
}

/// CompositeField::fieldByName()
pub fn field_by_name(rc: &FieldRc, name: &str) -> Option<FieldRc> {
    children_of(rc).field_by_name(name)
}

/// CompositeField::push() (TabSet::push sets the tab's TabSet first)
pub fn push(rc: &FieldRc, field: FieldRc) {
    rc.borrow().before_insert_child(&field);
    children_of(rc).push(field);
}

/// CompositeField::unshift()
pub fn unshift(rc: &FieldRc, field: FieldRc) {
    rc.borrow().before_insert_child(&field);
    children_of(rc).unshift(field);
}

/// CompositeField::insertBefore()
pub fn insert_before(rc: &FieldRc, insert_before: &str, field: FieldRc, append_if_missing: bool) -> Option<FieldRc> {
    rc.borrow().before_insert_child(&field);
    children_of(rc).insert_before(insert_before, field, append_if_missing)
}

/// CompositeField::insertAfter()
pub fn insert_after(rc: &FieldRc, insert_after: &str, field: FieldRc, append_if_missing: bool) -> Option<FieldRc> {
    rc.borrow().before_insert_child(&field);
    children_of(rc).insert_after(insert_after, field, append_if_missing)
}

/// CompositeField::removeByName()
pub fn remove_by_name(rc: &FieldRc, field_name: &str, data_field_only: bool) {
    children_of(rc).remove_by_name(field_name, data_field_only);
}

/// CompositeField::replaceField()
pub fn replace_field(rc: &FieldRc, field_name: &str, new_field: FieldRc, data_field_only: bool) -> bool {
    children_of(rc).replace_field(field_name, new_field, data_field_only)
}

/// FormField::setForm() on a handle
pub fn set_form(rc: &FieldRc, form: Option<Weak<Form>>) {
    rc.borrow_mut().set_form(form);
}

/// CompositeField::fieldPosition()
pub fn field_position(rc: &FieldRc, name: &str) -> Option<usize> {
    let field = field_by_name(rc, name)?;
    let wanted = field.borrow().get_name();
    children_of(rc).items().iter().position(|c| c.borrow().get_name() == wanted)
}

/// render helper used by subclasses that keep FormField::FieldHolder()
pub fn field_holder(this: &dyn FormFieldTrait, r: &Renderer, props: Props) -> String {
    form_field::field_holder(this, r, props)
}

fn transform_children(this: &dyn FormFieldTrait, transform: fn(&FieldRc) -> FieldRc, disabled: bool) -> FieldRc {
    let clone = this.clone_field();
    let new_children = FieldList::new(composite(this).children.items().iter().map(transform).collect());
    set_children(&clone, new_children);
    {
        let mut c = clone.borrow_mut();
        if disabled {
            c.set_disabled(true);
        } else {
            c.set_readonly(true);
        }
        c.base_mut().add_extra_class(&this.extra_class());
        c.base_mut().description = this.base().description.clone();
        if disabled {
            for (k, v) in this.base().attributes.entries() {
                c.base_mut().set_attribute(&k.to_value().to_php_string(), v.clone());
            }
        }
    }
    clone
}

/// CompositeField::performReadonlyTransformation()
pub fn perform_readonly_transformation(this: &dyn FormFieldTrait) -> FieldRc {
    transform_children(this, form_field::transform_readonly, false)
}

/// CompositeField::performDisabledTransformation()
pub fn perform_disabled_transformation(this: &dyn FormFieldTrait) -> FieldRc {
    transform_children(this, form_field::transform_disabled, true)
}
