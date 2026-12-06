//! `HTMLPurifier_AttrCollections`: defines common attribute collections that modules reference

use crate::attr_types::AttrTypes;
use crate::element_def::AttrSpec;
use crate::html_module::HTMLModule;
use crate::php::{self, Key, PArray};

/// `HTMLPurifier_AttrCollections`
#[derive(Clone, Default)]
pub struct AttrCollections {
    /// Associative array of attribute collections, indexed by name.
    pub info: PArray<PArray<AttrSpec>>,
}

impl AttrCollections {
    /// Performs all expansions on internal data for use by other inclusions It also collects all
    /// attribute collection extensions from modules
    pub fn new(attr_types: &AttrTypes, modules: &[&dyn HTMLModule]) -> Self {
        let mut c = AttrCollections::default();
        c.do_construct(attr_types, modules);
        c
    }

    /// `doConstruct()`
    pub fn do_construct(&mut self, attr_types: &AttrTypes, modules: &[&dyn HTMLModule]) {
        // load extensions from the modules
        for module in modules {
            for (coll_i, coll) in module.base().attr_collections.iter() {
                if !self.info.has(coll_i) {
                    self.info.set(coll_i.clone(), PArray::new());
                }
                let target = self.info.get_mut(coll_i).unwrap();
                for (attr_i, attr) in coll.iter() {
                    if *attr_i == Key::I(0) {
                        if let (Some(AttrSpec::Includes(existing)), AttrSpec::Includes(add)) = (target.get(attr_i), attr) {
                            // merge in includes
                            let mut merged = existing.clone();
                            merged.extend(add.iter().cloned());
                            target.set(attr_i.clone(), AttrSpec::Includes(merged));
                            continue;
                        }
                    }
                    target.set(attr_i.clone(), attr.clone());
                }
            }
        }
        // perform internal expansions and inclusions
        let names: Vec<Key> = self.info.keys().cloned().collect();
        for name in names {
            // merge attribute collections that include others
            let mut attr = self.info.get(&name).cloned().unwrap_or_default();
            self.perform_inclusions(&mut attr);
            self.info.set(name.clone(), attr);
            // replace string identifiers with actual attribute objects
            let mut attr = self.info.get(&name).cloned().unwrap_or_default();
            self.expand_identifiers(&mut attr, attr_types);
            self.info.set(name, attr);
        }
    }

    /// Takes a reference to an attribute associative array and performs all inclusions specified by the
    /// zero index.
    pub fn perform_inclusions(&self, attr: &mut PArray<AttrSpec>) {
        let Some(AttrSpec::Includes(merge)) = attr.get(&Key::I(0)).cloned() else {
            if attr.has(&Key::I(0)) {
                attr.remove(&Key::I(0));
            }
            return;
        };
        let mut merge = merge;
        let mut seen: PArray<bool> = PArray::new(); // recursion guard
        // loop through all the inclusions
        let mut i = 0;
        while i < merge.len() {
            let name = merge[i].clone();
            i += 1;
            if seen.has_s(&name) {
                continue;
            }
            seen.set(name.as_str(), true);
            // foreach attribute of the inclusion, copy it over
            let Some(coll) = self.info.get_s(&name) else {
                continue;
            };
            for (key, value) in coll.iter() {
                if attr.has(key) {
                    continue;
                } // also catches more inclusions
                attr.set(key.clone(), value.clone());
            }
            if let Some(AttrSpec::Includes(more)) = coll.get(&Key::I(0)) {
                // recursion
                merge.extend(more.iter().cloned());
            }
        }
        attr.remove(&Key::I(0));
    }

    /// Expands all string identifiers in an attribute array by replacing them with the appropriate
    /// values inside HTMLPurifier_AttrTypes
    pub fn expand_identifiers(&self, attr: &mut PArray<AttrSpec>, attr_types: &AttrTypes) {
        // because foreach will process new elements we add, make sure we skip duplicates
        let mut processed: PArray<bool> = PArray::new();
        let snapshot = attr.clone();
        for (def_i, def) in snapshot.iter() {
            // skip inclusions
            if *def_i == Key::I(0) {
                continue;
            }
            let mut def_i = def_i.clone();
            if processed.has(&def_i) {
                continue;
            }
            // determine whether or not attribute is required
            let name = def_i.as_string();
            let required = name.contains('*');
            if required {
                // rename the definition
                attr.remove(&def_i);
                def_i = Key::from_str(php::trim_chars(&name, "*"));
                attr.set(def_i.clone(), def.clone());
            }
            processed.set(def_i.clone(), true);
            // if we've already got a literal object, move on
            if let AttrSpec::Def(d) = def {
                // preserve previous required
                let r = d.base().required.get();
                d.base().required.set(required || r);
                continue;
            }
            let type_ = match def {
                AttrSpec::False => {
                    attr.remove(&def_i);
                    continue;
                }
                AttrSpec::Type(t) => t.clone(),
                // inclusions under another key are not a type
                AttrSpec::Includes(_) | AttrSpec::Def(_) => {
                    attr.remove(&def_i);
                    continue;
                }
            };
            let t = attr_types.get(&type_);
            t.base().required.set(required);
            attr.set(def_i, AttrSpec::Def(t));
        }
    }
}
