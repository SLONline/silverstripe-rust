//! `SilverStripe\Forms\TabSet` – a set of Tabs (or nested TabSets).

use std::rc::Weak;

use super::composite_field::{self, CompositeField, COMPOSITE_FIELD};
use super::field_list::FieldList;
use super::form::Form;
use super::form_field::{self, FieldRc, FieldWeak, FormField, FormFieldTrait, Props};
use super::tab::Tab;
use crate::core::convert::raw2htmlid;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\TabSet`.
pub const TAB_SET: &str = "SilverStripe\\Forms\\TabSet";
const ANCESTRY: &[&str] = &[TAB_SET, COMPOSITE_FIELD, form_field::FORM_FIELD];
/// PHP class name `SilverStripe\Forms\PrintableTransformation_TabSet`.
pub const PRINTABLE_TRANSFORMATION_TAB_SET: &str = "SilverStripe\\Forms\\PrintableTransformation_TabSet";
const PRINTABLE_ANCESTRY: &[&str] = &[PRINTABLE_TRANSFORMATION_TAB_SET, TAB_SET, COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `TabSet`: a set of Tabs (or nested TabSets).
#[derive(Clone)]
pub struct TabSet {
    /// The parent class part (`CompositeField`); PHP inheritance is modelled by embedding.
    pub composite_field: CompositeField,
    /// `$tabSet`: the parent TabSet of a nested TabSet (weak).
    pub tab_set: Option<FieldWeak>,
    /// `$id`: the TabSet's HTML ID.
    pub id: String,
    /// a `PrintableTransformation_TabSet` (FieldHolder(): each tab under a heading)
    pub printable: bool,
}

impl TabSet {
    /// TabSet::__construct($name, $titleOrTab = null, ...$tabs) – the tabs get `setTabSet($this)` in
    /// after_construct
    pub fn new(name: &str, title: Option<&str>, tabs: Vec<FieldRc>) -> TabSet {
        let title = match title {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => form_field::name_to_label(name),
        };
        let mut composite_field = CompositeField::new(tabs);
        composite_field.form_field.schema_component = Some("Tabs".into());
        composite_field.form_field.name = name.into();
        composite_field.form_field.title = PhpValue::Str(title);
        TabSet { composite_field, tab_set: None, id: raw2htmlid(name), printable: false }
    }

    /// `new PrintableTransformation_TabSet($tabs)`: a nameless CompositeField of the tabs (the TabSet
    /// constructor is not called: the tabs keep their tab set)
    pub fn printable(tabs: FieldList) -> TabSet {
        let mut composite_field = CompositeField::new(tabs.items());
        composite_field.form_field.schema_component = Some("Tabs".into());
        TabSet { composite_field, tab_set: None, id: String::new(), printable: true }
    }

    /// TabSet::Tabs()
    pub fn tabs(&self) -> FieldList {
        self.composite_field.children.clone()
    }

    /// TabSet::changeTabOrder()
    pub fn change_tab_order(rc: &FieldRc, tab_names: &[&str]) {
        let tabs = rc.borrow().as_composite().unwrap().children.items();
        let mut existing: Vec<(String, FieldRc)> = tabs.into_iter().map(|t| { let n = t.borrow().get_name(); (n, t) }).collect();
        let mut ordered = vec![];
        for name in tab_names {
            if let Some(i) = existing.iter().position(|(n, _)| n == name) {
                ordered.push(existing.remove(i).1);
            }
        }
        ordered.extend(existing.into_iter().map(|(_, t)| t));
        // TabSet::setTabs() replaces the children without setContainerField()
        if let Some(c) = rc.borrow_mut().as_composite_mut() {
            c.children = FieldList::new(ordered);
        }
    }
}

/// `$tab->setTabSet($tabSet)` for a Tab or TabSet handle
pub fn set_tab_set(tab: &FieldRc, tab_set: Option<FieldWeak>) {
    let mut t = tab.borrow_mut();
    if let Some(t) = t.downcast_mut::<Tab>() {
        t.tab_set = tab_set;
    } else if let Some(t) = t.downcast_mut::<TabSet>() {
        t.tab_set = tab_set;
    }
}

/// The transformed tabs keep their tab set (PHP: the clone still references the original TabSet, whose ID is the
/// same)
fn relink_tabs(rc: FieldRc) -> FieldRc {
    let tabs = rc.borrow().as_composite().map(|c| c.children.items()).unwrap_or_default();
    for t in tabs {
        set_tab_set(&t, Some(std::rc::Rc::downgrade(&rc)));
    }
    rc
}

fn after_construct(rc: &FieldRc) {
    composite_field::after_construct(rc);
    if rc.borrow().downcast_ref::<TabSet>().is_some_and(|t| t.printable) {
        return;
    }
    let tabs = rc.borrow().as_composite().unwrap().children.items();
    for t in tabs {
        set_tab_set(&t, Some(std::rc::Rc::downgrade(rc)));
    }
}

impl FormFieldTrait for TabSet {
    crate::form_field_boilerplate!(composite_field.form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        relink_tabs(composite_field::perform_readonly_transformation(self))
    }
    fn perform_disabled_transformation(&self) -> FieldRc {
        relink_tabs(composite_field::perform_disabled_transformation(self))
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        if self.printable {
            PRINTABLE_ANCESTRY
        } else {
            ANCESTRY
        }
    }
    fn after_construct(&self) -> fn(&FieldRc) {
        after_construct
    }
    fn before_insert_child(&self, child: &FieldRc) {
        set_tab_set(child, self.composite_field.form_field.self_ref.clone());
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
    /// TabSet::ID()
    fn id(&self) -> String {
        match self.tab_set.as_ref().and_then(Weak::upgrade) {
            Some(ts) => format!("{}_{}_set", ts.borrow().id(), self.id),
            None => self.id.clone(),
        }
    }
    fn extra_class(&self) -> String {
        composite_field::extra_class(self)
    }
    /// TabSet::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        self.composite_field.form_field.attributes.merge(&PhpValue::assoc(vec![
            ("id", PhpValue::Str(self.id())),
            ("class", PhpValue::Str(self.extra_class())),
        ]))
    }
    /// TabSet::FieldHolder()
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        if self.printable {
            // PrintableTransformation_TabSet::FieldHolder(): sub-tabs get a h2, top tabs a h1
            let tag = if self.tab_set.as_ref().and_then(Weak::upgrade).is_some() { "h2>" } else { "h1>" };
            let mut ret = String::new();
            for tab in self.composite_field.children.items() {
                let tab = tab.borrow();
                ret.push_str(&format!("<{tag}{}</{tag}\n", tab.title().to_php_string()));
                ret.push_str(&tab.field_holder(r, Props::default()));
            }
            return ret;
        }
        let t = form_field::templates(self, self.composite_field.form_field.template.as_deref(), "");
        form_field::render_with(self, r, &t, props)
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
    /// TabSet::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut d = form_field::get_schema_state_defaults(self);
        d.set("hideNav", PhpValue::Bool(false));
        d
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "tabs" => Some(self.composite_field.children.to_value()),
            _ => composite_field::lookup(self, name, args, r),
        }
    }
}

#[allow(unused)]
fn _unused(_: &FormField) {}
