//! `HTMLPurifier_ContentSets`: object that manages content sets.

use std::rc::Rc;

use regex::{Captures, Regex};

use crate::child_def::custom::Custom;
use crate::child_def::empty::Empty;
use crate::child_def::optional::Optional;
use crate::child_def::required::{Elements, Required};
use crate::child_def::ChildDefRef;
use crate::element_def::{ChildSlot, ElementDef};
use crate::html_module::HTMLModule;
use crate::php::PArray;

/// `HTMLPurifier_ContentSets`
#[derive(Clone, Default)]
pub struct ContentSets {
    /// List of content set strings (string identifier => content set string).
    pub info: PArray<String>,
    /// List of content set lookups (element => true) for use in HTMLDefinition.
    pub lookup: PArray<PArray<bool>>,
    /// Synchronized list of defined content sets (keys of info).
    keys: Vec<String>,
    /// Synchronized list of defined content values (values of info).
    values: Vec<String>,
}

impl ContentSets {
    /// Merges in module's content sets, expands identifiers in the content sets and populates the keys,
    /// values and lookup member variables.
    pub fn new(modules: &[&dyn HTMLModule]) -> Self {
        let mut cs = ContentSets::default();
        // populate content_sets based on module hints
        // sorry, no way of overloading
        for module in modules {
            for (key, value) in module.base().content_sets.iter() {
                let temp = Self::convert_to_lookup(value);
                let merged = match cs.lookup.get(key) {
                    // add it into the existing content set
                    Some(existing) => existing.merge(&temp),
                    None => temp,
                };
                cs.lookup.set(key.clone(), merged);
            }
        }
        let mut old_lookup: Option<PArray<PArray<bool>>> = None;
        while old_lookup.as_ref() != Some(&cs.lookup) {
            old_lookup = Some(cs.lookup.clone());
            // foreach works over a copy of the array
            let snapshot = cs.lookup.clone();
            for (i, set) in snapshot.iter() {
                let mut add = PArray::new();
                for (element, _) in set.iter() {
                    if let Some(sub) = cs.lookup.get(element).cloned() {
                        add = add.plus(&sub);
                        if let Some(target) = cs.lookup.get_mut(i) {
                            target.remove(element);
                        }
                    }
                }
                let merged = cs.lookup.get(i).cloned().unwrap_or_default().plus(&add);
                cs.lookup.set(i.clone(), merged);
            }
        }
        for (key, lookup) in cs.lookup.iter() {
            let names: Vec<String> = lookup.keys().map(|k| k.as_string()).collect();
            cs.info.set(key.clone(), names.join(" | "));
        }
        cs.keys = cs.info.keys().map(|k| k.as_string()).collect();
        cs.values = cs.info.values().cloned().collect();
        cs
    }

    /// Accepts a definition; generates and assigns a ChildDef for it
    pub fn generate_child_def(&self, def: &mut ElementDef, module: &dyn HTMLModule) {
        if def.child.def().is_some() {
            // Assume that child is already generated
            return;
        }
        if let Some(content_model) = &def.content_model {
            if !self.keys.is_empty() {
                let re = Regex::new(&format!(r"(?-u:\b)({})(?-u:\b)", self.keys.join("|"))).unwrap();
                let replaced = re.replace_all(content_model, |m: &Captures| self.generate_child_def_callback(m)).into_owned();
                def.content_model = Some(replaced);
            }
        }
        // :TODO: Since this is attached to the ElementDef, the ContentSets object knows nothing about
        // it. Content sets are only applied to child definitions at the time of generation.
        def.child = match self.get_child_def(def, module) {
            Some(c) => ChildSlot::Def(c),
            None => ChildSlot::False,
        };
    }

    /// the replacement of one content set name
    pub fn generate_child_def_callback(&self, matches: &Captures) -> String {
        self.info.get_s(&matches[0]).cloned().unwrap_or_default()
    }

    /// Instantiates a ChildDef based on content_model and content_model_type member variables in
    /// HTMLPurifier_ElementDef
    ///
    /// Note: This will also defer to modules for custom HTMLPurifier_ChildDef subclasses that need it.
    pub fn get_child_def(&self, def: &ElementDef, module: &dyn HTMLModule) -> Option<ChildDefRef> {
        let value = def.content_model.clone().unwrap_or_default();
        match def.content_model_type.as_deref() {
            Some("required") => return Some(Rc::new(Required::new(Elements::Str(value)))),
            Some("optional") => return Some(Rc::new(Optional::new(Elements::Str(value)))),
            Some("empty") => return Some(Rc::new(Empty::new())),
            Some("custom") => return Some(Rc::new(Custom::new(&value))),
            _ => {}
        }
        // defer to its module
        let mut ret = None;
        if module.base().defines_child_def {
            // save a func call
            ret = module.get_child_def(def);
        }
        if ret.is_some() {
            return ret;
        }
        // error-out
        crate::php::throw("Exception", "Could not determine which ChildDef class to instantiate")
    }

    /// Converts a string list of elements separated by pipes into a lookup array.
    fn convert_to_lookup(string: &str) -> PArray<bool> {
        let mut ret = PArray::new();
        for k in string.replace(' ', "").split('|') {
            ret.set(k, true);
        }
        ret
    }
}
