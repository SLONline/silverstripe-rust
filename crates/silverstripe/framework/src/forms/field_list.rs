//! `SilverStripe\Forms\FieldList` – an ordered list of fields; shared like the PHP object (cloning the handle
//! does not copy the list).

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::composite_field;
use super::form::Form;
use super::form_field::{self, FieldRc, FieldWeak, FormFieldTrait};
use super::tab::Tab;
use super::tab_set::TabSet;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// The shared state of a [`FieldList`].
pub struct FieldListData {
    /// The fields, in order.
    pub items: Vec<FieldRc>,
    /// the CompositeField that owns this list
    pub container_field: Option<FieldWeak>,
}

/// A weak handle to a [`FieldList`] (a field's `container_field_list`).
pub type FieldListWeak = Weak<RefCell<FieldListData>>;

#[derive(Clone)]
/// `SilverStripe\Forms\FieldList`: a shared handle to an ordered list of fields (clones share the list).
pub struct FieldList(pub Rc<RefCell<FieldListData>>);

impl Default for FieldList {
    fn default() -> Self {
        FieldList::new(vec![])
    }
}

impl FieldList {
    /// FieldList::transform($trans)
    pub fn transform(&self, trans: fn(&FieldRc) -> FieldRc) -> FieldList {
        FieldList::new(self.items().iter().map(trans).collect())
    }

    /// FieldList::makeReadonly()
    pub fn make_readonly(&self) -> FieldList {
        self.transform(super::form_field::transform_readonly)
    }

    /// FieldList::makeFieldReadonly($field) (a missing field is a PHP warning and is skipped)
    pub fn make_field_readonly(&self, names: &[&str]) {
        for name in names {
            if let Some(src) = self.data_field_by_name(name) {
                let ro = src.borrow().perform_readonly_transformation();
                self.replace_field(name, ro, true);
            }
        }
    }

    /// FieldList::__construct()
    pub fn new(items: Vec<FieldRc>) -> FieldList {
        let list = FieldList(Rc::new(RefCell::new(FieldListData { items: vec![], container_field: None })));
        for item in &items {
            item.borrow_mut().base_mut().container_field_list = Some(list.downgrade());
        }
        list.0.borrow_mut().items = items;
        list
    }

    /// A weak handle to this list.
    pub fn downgrade(&self) -> FieldListWeak {
        Rc::downgrade(&self.0)
    }

    /// The list of a weak handle, if it still exists.
    pub fn upgrade(w: &FieldListWeak) -> Option<FieldList> {
        w.upgrade().map(FieldList)
    }

    /// Whether both handles point to the same list (PHP `===`).
    pub fn ptr_eq(&self, other: &FieldList) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// the items (a snapshot of the handles)
    pub fn items(&self) -> Vec<FieldRc> {
        self.0.borrow().items.clone()
    }

    /// `FieldList::count()`: the number of top-level fields.
    pub fn count(&self) -> usize {
        self.0.borrow().items.len()
    }

    /// `FieldList::first()`: the first top-level field.
    pub fn first(&self) -> Option<FieldRc> {
        self.0.borrow().items.first().cloned()
    }

    /// FieldList::recursiveWalk()
    pub fn recursive_walk(&self, callback: &mut dyn FnMut(&FieldRc)) {
        let mut stack = self.items();
        while !stack.is_empty() {
            let field = stack.remove(0);
            callback(&field);
            let children = field.borrow().as_composite().map(|c| c.children.items());
            if let Some(children) = children {
                stack.splice(0..0, children);
            }
        }
    }

    /// FieldList::flattenFields()
    pub fn flatten_fields(&self) -> FieldList {
        let mut fields = vec![];
        self.recursive_walk(&mut |f| fields.push(f.clone()));
        FieldList::new(fields)
    }

    /// FieldList::getDataFields($includeManagedFields) – fields with data by name (a repeated name keeps the
    /// first field; PHP throws), with `include_managed_fields` also the fields of ChildFieldManagers
    pub fn get_data_fields(&self, include_managed_fields: bool) -> Vec<(String, FieldRc)> {
        let mut fields: Vec<(String, FieldRc)> = vec![];
        self.recursive_walk(&mut |f| {
            let b = f.borrow();
            if !b.has_data() {
                return;
            }
            let name = b.get_name();
            if !fields.iter().any(|(n, _)| *n == name) {
                fields.push((name, f.clone()));
            }
        });
        if !include_managed_fields {
            return fields;
        }
        // Recursively add managed fields (not cached: the manager may swap the fields between calls)
        fn add_data_field(field: &FieldRc, fields: &mut Vec<(String, FieldRc)>) {
            let Some(managed) = super::child_field_manager::managed_fields(field) else { return };
            for managed_field in managed {
                add_data_field(&managed_field, fields);
                // (PHP returns here: the managed fields after one without data are skipped)
                if !managed_field.borrow().has_data() {
                    return;
                }
                let name = managed_field.borrow().get_name();
                if !fields.iter().any(|(n, _)| *n == name) {
                    fields.push((name, managed_field.clone()));
                }
            }
        }
        self.recursive_walk(&mut |f| add_data_field(f, &mut fields));
        fields
    }

    /// FieldList::saveableFields(): with the fields of ChildFieldManagers (before the manager)
    pub fn saveable_fields(&self) -> Vec<(String, FieldRc)> {
        fn add_saveable_field(field: &FieldRc, fields: &mut Vec<(String, FieldRc)>) {
            if let Some(managed) = super::child_field_manager::managed_fields(field) {
                for managed_field in managed {
                    add_saveable_field(&managed_field, fields);
                }
            }
            let b = field.borrow();
            if !b.as_dyn().can_submit_value() {
                return;
            }
            let name = b.get_name();
            if !fields.iter().any(|(n, _)| *n == name) {
                fields.push((name, field.clone()));
            }
        }
        let mut fields: Vec<(String, FieldRc)> = vec![];
        self.recursive_walk(&mut |f| add_saveable_field(f, &mut fields));
        fields
    }

    /// FieldList::dataFieldNames()
    pub fn data_field_names(&self) -> Vec<String> {
        self.get_data_fields(true).into_iter().map(|(n, _)| n).collect()
    }

    /// FieldList::addFieldToTab()
    pub fn add_field_to_tab(&self, tab_name: &str, field: FieldRc, insert_before: Option<&str>) -> Result<(), String> {
        let tab = self.find_or_make_tab(tab_name, None)?;
        match insert_before {
            Some(b) if !b.is_empty() => {
                composite_field::insert_before(&tab, b, field, true);
            }
            _ => composite_field::push(&tab, field),
        }
        Ok(())
    }

    /// FieldList::addFieldsToTab()
    pub fn add_fields_to_tab(&self, tab_name: &str, fields: Vec<FieldRc>, insert_before: Option<&str>) -> Result<(), String> {
        let tab = self.find_or_make_tab(tab_name, None)?;
        for field in fields {
            let name = field.borrow().get_name();
            if let Some(b) = insert_before.filter(|b| !b.is_empty()) {
                composite_field::insert_before(&tab, b, field, true);
            } else if !name.is_empty() && composite_field::field_by_name(&tab, &name).is_some() {
                self.replace_field(&name, field, true);
            } else {
                composite_field::push(&tab, field);
            }
        }
        Ok(())
    }

    /// FieldList::removeFieldFromTab()
    pub fn remove_field_from_tab(&self, tab_name: &str, field_name: &str) {
        if let Ok(Some(tab)) = self.find_tab(tab_name) {
            composite_field::remove_by_name(&tab, field_name, false);
        }
    }

    /// FieldList::removeFieldsFromTab()
    pub fn remove_fields_from_tab(&self, tab_name: &str, fields: &[&str]) {
        if let Ok(Some(tab)) = self.find_tab(tab_name) {
            for f in fields {
                composite_field::remove_by_name(&tab, f, false);
            }
        }
    }

    /// FieldList::removeByName()
    pub fn remove_by_name(&self, field_name: &str, data_field_only: bool) {
        let wanted = PhpValue::str(field_name);
        for (i, child) in self.items().into_iter().enumerate() {
            let (child_name, has_data, is_composite) = {
                let c = child.borrow();
                let mut n = c.get_name();
                if n.is_empty() || n == "0" {
                    n = c.title().to_php_string();
                }
                (n, c.has_data(), c.as_composite().is_some())
            };
            if PhpValue::str(child_name).loose_eq(&wanted) && (!data_field_only || has_data) {
                child.borrow_mut().base_mut().container_field_list = None;
                self.0.borrow_mut().items.remove(i);
                break;
            } else if is_composite {
                composite_field::remove_by_name(&child, field_name, data_field_only);
            }
        }
    }

    /// FieldList::replaceField()
    pub fn replace_field(&self, field_name: &str, new_field: FieldRc, data_field_only: bool) -> bool {
        let wanted = PhpValue::str(field_name);
        for (i, field) in self.items().into_iter().enumerate() {
            let (name, has_data, is_composite) = {
                let f = field.borrow();
                (f.get_name(), f.has_data(), f.as_composite().is_some())
            };
            if PhpValue::str(name).loose_eq(&wanted) && (!data_field_only || has_data) {
                self.0.borrow_mut().items[i] = new_field.clone();
                new_field.borrow_mut().base_mut().container_field_list = Some(self.downgrade());
                field.borrow_mut().base_mut().container_field_list = None;
                return true;
            } else if is_composite && composite_field::replace_field(&field, field_name, new_field.clone(), true) {
                return true;
            }
        }
        false
    }

    /// FieldList::renameField()
    pub fn rename_field(&self, field_name: &str, new_title: &str) -> bool {
        let Some(field) = self.data_field_by_name(field_name) else { return false };
        field.borrow_mut().set_title(PhpValue::str(new_title));
        let ok = field.borrow().title().loose_eq(&PhpValue::str(new_title));
        ok
    }

    /// FieldList::hasTabSet()
    pub fn has_tab_set(&self) -> bool {
        self.items().iter().any(|f| f.borrow().as_any().is::<TabSet>())
    }

    /// FieldList::findTab()
    pub fn find_tab(&self, tab_name: &str) -> Result<Option<FieldRc>, String> {
        let mut current: Option<FieldRc> = None;
        for (k, part) in tab_name.split('.').enumerate() {
            current = if k == 0 {
                self.field_by_name(part)
            } else {
                match &current {
                    Some(c) => composite_field::field_by_name(c, part),
                    None => return Ok(None),
                }
            };
        }
        check_is_tab_or_tab_set_or_null(tab_name, current.as_ref())?;
        Ok(current)
    }

    /// FieldList::findOrMakeTab()
    pub fn find_or_make_tab(&self, tab_name: &str, title: Option<&str>) -> Result<FieldRc, String> {
        let parts: Vec<&str> = tab_name.split('.').collect();
        let last_idx = parts.len() - 1;
        let mut current: Option<FieldRc> = None;
        for (k, part) in parts.iter().enumerate() {
            let parent = current.clone();
            current = match &parent {
                None => self.field_by_name(part),
                Some(p) => composite_field::field_by_name(p, part),
            };
            if current.is_none() {
                let parent_is_tab_set = parent.as_ref().is_some_and(|p| p.borrow().as_any().is::<TabSet>());
                if parent_is_tab_set {
                    let new = if k == last_idx {
                        form_field::rc(Tab::new(part, title, vec![]))
                    } else {
                        form_field::rc(TabSet::new(part, None, vec![]))
                    };
                    composite_field::push(parent.as_ref().unwrap(), new.clone());
                    current = Some(new);
                } else {
                    let (class, with_name) = match &parent {
                        Some(p) => {
                            let p = p.borrow();
                            (p.as_dyn().class_name().to_string(), format!(" named '{}'", p.get_name()))
                        }
                        None => ("SilverStripe\\Forms\\FieldList".to_string(), String::new()),
                    };
                    return Err(format!(
                        "FieldList::addFieldToTab() Tried to add a tab to object '{class}'{with_name} - '{part}' didn't exist."
                    ));
                }
            }
        }
        check_is_tab_or_tab_set_or_null(tab_name, current.as_ref())?;
        Ok(current.unwrap())
    }

    /// FieldList::fieldByName()
    pub fn field_by_name(&self, full_name: &str) -> Option<FieldRc> {
        let (name, remainder) = match full_name.split_once('.') {
            Some((n, r)) => (n, Some(r)),
            None => (full_name, None),
        };
        for child in self.items() {
            let (child_name, child_id) = {
                let c = child.borrow();
                (c.get_name(), composite_field::tab_id_property(c.as_dyn()))
            };
            if full_name.trim() == child_name.trim() || Some(full_name) == child_id.as_deref() {
                return Some(child);
            } else if name.trim() == child_name.trim() || Some(name) == child_id.as_deref() {
                return match remainder {
                    Some(rest) if !rest.is_empty() => {
                        if child.borrow().as_composite().is_some() {
                            composite_field::field_by_name(&child, rest)
                        } else {
                            None
                        }
                    }
                    _ => Some(child),
                };
            }
        }
        None
    }

    /// FieldList::dataFieldByName()
    pub fn data_field_by_name(&self, name: &str) -> Option<FieldRc> {
        for (_, child) in self.get_data_fields(false) {
            let (child_name, child_id) = {
                let c = child.borrow();
                (c.get_name(), composite_field::tab_id_property(c.as_dyn()))
            };
            if name.trim() == child_name.trim() || Some(name) == child_id.as_deref() {
                return Some(child);
            }
        }
        None
    }

    /// FieldList::insertBefore()
    pub fn insert_before(&self, name: &str, item: FieldRc, append_if_missing: bool) -> Option<FieldRc> {
        self.on_before_insert(&item);
        for (i, child) in self.items().into_iter().enumerate() {
            let (child_name, child_id, is_composite) = {
                let c = child.borrow();
                (c.get_name(), composite_field::tab_id_property(c.as_dyn()), c.as_composite().is_some())
            };
            if name == child_name || Some(name) == child_id.as_deref() {
                self.0.borrow_mut().items.insert(i, item.clone());
                item.borrow_mut().base_mut().container_field_list = Some(self.downgrade());
                return Some(item);
            } else if is_composite {
                if let Some(ret) = composite_field::insert_before(&child, name, item.clone(), false) {
                    return Some(ret);
                }
            }
        }
        if append_if_missing {
            self.push(item.clone());
            return Some(item);
        }
        None
    }

    /// FieldList::insertAfter()
    pub fn insert_after(&self, name: &str, item: FieldRc, append_if_missing: bool) -> Option<FieldRc> {
        self.on_before_insert(&item);
        for (i, child) in self.items().into_iter().enumerate() {
            let (child_name, child_id, is_composite) = {
                let c = child.borrow();
                (c.get_name(), composite_field::tab_id_property(c.as_dyn()), c.as_composite().is_some())
            };
            if name == child_name || Some(name) == child_id.as_deref() {
                self.0.borrow_mut().items.insert(i + 1, item.clone());
                item.borrow_mut().base_mut().container_field_list = Some(self.downgrade());
                return Some(item);
            } else if is_composite {
                if let Some(ret) = composite_field::insert_after(&child, name, item.clone(), false) {
                    return Some(ret);
                }
            }
        }
        if append_if_missing {
            self.push(item.clone());
            return Some(item);
        }
        None
    }

    /// FieldList::push()
    pub fn push(&self, item: FieldRc) {
        self.on_before_insert(&item);
        item.borrow_mut().base_mut().container_field_list = Some(self.downgrade());
        self.0.borrow_mut().items.push(item);
    }

    /// ArrayList::remove($item): every occurrence of the field
    pub fn remove(&self, item: &FieldRc) {
        self.0.borrow_mut().items.retain(|f| !Rc::ptr_eq(f, item));
    }

    /// FieldList::shift()
    pub fn shift(&self) -> Option<FieldRc> {
        let removed = {
            let mut d = self.0.borrow_mut();
            if d.items.is_empty() { None } else { Some(d.items.remove(0)) }
        };
        if let Some(r) = &removed {
            r.borrow_mut().base_mut().container_field_list = None;
        }
        removed
    }

    /// FieldList::unshift()
    pub fn unshift(&self, item: FieldRc) {
        self.on_before_insert(&item);
        item.borrow_mut().base_mut().container_field_list = Some(self.downgrade());
        self.0.borrow_mut().items.insert(0, item);
    }

    /// FieldList::onBeforeInsert(): a field with the same name is removed from the whole tree
    fn on_before_insert(&self, item: &FieldRc) {
        let name = item.borrow().get_name();
        if !name.is_empty() && name != "0" {
            self.root_field_list().remove_by_name(&name, true);
        }
    }

    /// FieldList::setForm()
    pub fn set_form(&self, form: &Rc<Form>) {
        for field in self.items() {
            composite_field::set_form(&field, Some(Rc::downgrade(form)));
        }
    }

    /// FieldList::setValues()
    pub fn set_values(&self, data: &PhpValue) {
        for (name, field) in self.get_data_fields(true) {
            if let Some(v) = data.get(&name).filter(|v| !v.is_null()) {
                field.borrow_mut().set_value(v.clone());
            }
        }
    }

    /// FieldList::HiddenFields()
    pub fn hidden_fields(&self) -> FieldList {
        let list: Vec<FieldRc> = self.get_data_fields(false).into_iter().map(|(_, f)| f).filter(|f| f.borrow().is_hidden_field()).collect();
        // ArrayList::push without re-parenting the fields (they stay in this list)
        FieldList(Rc::new(RefCell::new(FieldListData { items: list, container_field: None })))
    }

    /// FieldList::VisibleFields()
    pub fn visible_fields(&self) -> FieldList {
        let list: Vec<FieldRc> = self.items().into_iter().filter(|f| !f.borrow().is_hidden_field()).collect();
        FieldList(Rc::new(RefCell::new(FieldListData { items: list, container_field: None })))
    }

    /// FieldList::rootFieldList()
    pub fn root_field_list(&self) -> FieldList {
        let container = self.0.borrow().container_field.as_ref().and_then(Weak::upgrade);
        match container {
            Some(c) => {
                let root = c.borrow().as_dyn().root_field_list();
                root.unwrap_or_else(|| self.clone())
            }
            None => self.clone(),
        }
    }

    /// `FieldList::getContainerField()`: the CompositeField that owns this list.
    pub fn get_container_field(&self) -> Option<FieldRc> {
        self.0.borrow().container_field.as_ref().and_then(Weak::upgrade)
    }

    /// `FieldList::setContainerField()`.
    pub fn set_container_field(&self, field: Option<FieldWeak>) {
        self.0.borrow_mut().container_field = field;
    }

    /// FieldList::changeFieldOrder()
    pub fn change_field_order(&self, field_names: &[&str]) {
        let mut field_map = self.get_data_fields(false);
        let mut fields = vec![];
        for name in field_names {
            if let Some(i) = field_map.iter().position(|(n, _)| n == name) {
                fields.push(field_map.remove(i).1);
            }
        }
        fields.extend(field_map.into_iter().map(|(_, f)| f));
        self.0.borrow_mut().items = fields;
    }

    /// FieldList::fieldPosition()
    pub fn field_position(&self, name: &str) -> Option<usize> {
        self.get_data_fields(false).iter().position(|(n, _)| PhpValue::str(n.as_str()).loose_eq(&PhpValue::str(name)))
    }

    /// FieldList::forTemplate()
    pub fn for_template(&self, r: &Renderer) -> String {
        self.items().iter().map(|f| f.borrow().field_holder(r, Default::default())).collect()
    }

    /// the list as a template value (`<% loop $Fields %>`)
    pub fn to_value(&self) -> Value {
        Value::List(Rc::new(self.items().iter().map(form_field::field_value).collect()))
    }

    /// the list as a template object with the FieldList methods (`$Fields.hasTabset`,
    /// `$Fields.fieldByName('Root')`) that also loops
    pub fn to_object_value(&self) -> Value {
        Value::Obj(Rc::new(FieldListView(self.clone())))
    }
}

/// template scope of a FieldList (ArrayList + FieldList methods)
pub struct FieldListView(pub FieldList);

impl crate::view::value::ViewData for FieldListView {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let items = self.0.items();
        Some(match name {
            "hastabset" => Value::Bool(self.0.has_tab_set()),
            "fieldbyname" => {
                let n = args.first().map(|a| a.raw(r)).unwrap_or_default();
                self.0.field_by_name(&n).map(|f| form_field::field_value(&f)).unwrap_or(Value::Null)
            }
            "datafieldbyname" => {
                let n = args.first().map(|a| a.raw(r)).unwrap_or_default();
                self.0.data_field_by_name(&n).map(|f| form_field::field_value(&f)).unwrap_or(Value::Null)
            }
            "count" => Value::Int(items.len() as i64),
            "exists" => Value::Bool(!items.is_empty()),
            "first" => items.first().map(form_field::field_value).unwrap_or(Value::Null),
            "last" => items.last().map(form_field::field_value).unwrap_or(Value::Null),
            // the inherited ArrayList methods (filter, exclude, find, map, column, sort, limit, ...)
            _ => {
                let list = crate::model::list::array_list::ArrayList::new(items.iter().map(form_field::field_value).collect());
                return crate::model::list::array_list::lookup(&list, name, args, r);
            }
        })
    }

    fn for_template(&self, r: &Renderer) -> String {
        self.0.for_template(r)
    }

    fn exists(&self) -> bool {
        self.0.count() > 0
    }

    fn items(&self) -> Option<Vec<Value>> {
        Some(self.0.items().iter().map(form_field::field_value).collect())
    }
}

/// FieldList::checkIsTabOrTabSetOrNull()
fn check_is_tab_or_tab_set_or_null(tab_name: &str, current: Option<&FieldRc>) -> Result<(), String> {
    if let Some(c) = current {
        let c = c.borrow();
        if !c.as_any().is::<Tab>() && !c.as_any().is::<TabSet>() {
            return Err(format!("{tab_name} is an instance of '{}', not Tab or TabSet", c.as_dyn().class_name()));
        }
    }
    Ok(())
}

#[allow(unused)]
fn _assert_trait_object(_: &dyn FormFieldTrait) {}
