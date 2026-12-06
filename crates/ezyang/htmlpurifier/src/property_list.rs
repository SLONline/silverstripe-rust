//! `HTMLPurifier_PropertyList`: a property list with a parent fallback, used for configuration values.

use std::cell::RefCell;
use std::rc::Rc;

use crate::php::{Key, PArray, Value};

/// Generic property list implementation
#[derive(Debug, Default)]
pub struct PropertyList {
    data: RefCell<PArray<Value>>,
    parent: RefCell<Option<Rc<PropertyList>>>,
    cache: RefCell<Option<PArray<Value>>>,
}

impl PropertyList {
    /// `new HTMLPurifier_PropertyList($parent)`
    pub fn new(parent: Option<Rc<PropertyList>>) -> Self {
        PropertyList { data: RefCell::new(PArray::new()), parent: RefCell::new(parent), cache: RefCell::new(None) }
    }
    /// Recursively retrieves the value for a key; throws `Key '$name' not found` when no list has it
    pub fn get(&self, name: &str) -> Value {
        if self.has(name) {
            return self.data.borrow().get_s(name).cloned().unwrap_or_default();
        }
        if let Some(p) = self.parent.borrow().as_ref() {
            return p.get(name);
        }
        crate::exception::throw(format!("Key '{name}' not found"))
    }
    /// Sets the value of a key, for this plist
    pub fn set(&self, name: &str, value: Value) {
        self.data.borrow_mut().set(Key::from_str(name), value);
    }
    /// Returns true if a given key exists
    pub fn has(&self, name: &str) -> bool {
        self.data.borrow().has_s(name)
    }
    /// Resets a value to the value of its parent, usually the default; with no name, resets all values
    pub fn reset(&self, name: Option<&str>) {
        match name {
            None => *self.data.borrow_mut() = PArray::new(),
            Some(n) => {
                self.data.borrow_mut().remove_s(n);
            }
        }
    }
    /// Squashes this property list and all of its parents into a single array
    pub fn squash(&self, force: bool) -> PArray<Value> {
        if let Some(c) = self.cache.borrow().as_ref() {
            if !force {
                return c.clone();
            }
        }
        let r = match self.parent.borrow().as_ref() {
            Some(p) => p.squash(force).merge(&self.data.borrow()),
            None => self.data.borrow().clone(),
        };
        *self.cache.borrow_mut() = Some(r.clone());
        r
    }
    /// Returns the parent plist
    pub fn get_parent(&self) -> Option<Rc<PropertyList>> {
        self.parent.borrow().clone()
    }
    /// Sets the parent plist
    pub fn set_parent(&self, plist: Option<Rc<PropertyList>>) {
        *self.parent.borrow_mut() = plist;
    }
}
