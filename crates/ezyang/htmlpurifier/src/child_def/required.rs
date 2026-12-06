//! `HTMLPurifier_ChildDef_Required`: definition that allows a set of elements, but disallows empty
//! children.

use std::cell::{Cell, RefCell};

use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::NodeRef;
use crate::php::{Key, PArray};

/// `HTMLPurifier_ChildDef_Required`
pub struct Required {
    /// Lookup table of allowed elements.
    pub elements: RefCell<PArray<bool>>,
    /// Whether or not the last passed node was all whitespace.
    pub(crate) whitespace: Cell<bool>,
}

/// What the constructor accepts: a string 'a | b', a list of names, or a lookup
pub enum Elements {
    /// `'a | b | c'`
    Str(String),
    /// `array('a', 'b')`
    List(Vec<String>),
    /// `array('a' => true)`
    Lookup(PArray<bool>),
}

impl Required {
    /// `new HTMLPurifier_ChildDef_Required($elements)`
    pub fn new(elements: Elements) -> Self {
        let list = match elements {
            Elements::Str(s) => s.replace(' ', "").split('|').map(String::from).collect::<Vec<_>>(),
            Elements::List(l) => l,
            Elements::Lookup(l) => return Required::from_lookup(l),
        };
        // the keys are sequential, so this is a list: flip it into a lookup (empty names are dropped)
        let mut elements: PArray<bool> = PArray::new();
        for name in list {
            elements.set(name.as_str(), true);
        }
        elements.retain(|k, _| !matches!(k, Key::I(0)) && !matches!(k, Key::S(s) if s.is_empty() || s == "0"));
        Required { elements: RefCell::new(elements), whitespace: Cell::new(false) }
    }

    /// `new HTMLPurifier_ChildDef_Required($lookup)` with an associative lookup
    pub fn from_lookup(lookup: PArray<bool>) -> Self {
        Required { elements: RefCell::new(lookup), whitespace: Cell::new(false) }
    }

    /// the shared `validateChildren()`
    pub fn validate_required(&self, children: &[NodeRef]) -> ChildResult {
        // Flag for subclasses
        self.whitespace.set(false);
        // if there are no tokens, delete parent node
        if children.is_empty() {
            return ChildResult::False;
        }
        // the new set of children
        let mut result: Vec<NodeRef> = Vec::new();
        // whether or not parsed character data is allowed this only happens if we are a containing elements
        let elements = self.elements.borrow();
        let pcdata_allowed = elements.isset("#PCDATA");
        // a little sanity check to make sure it's not ALL whitespace
        let mut all_whitespace = true;
        let mut stack: Vec<NodeRef> = children.iter().rev().cloned().collect();
        while let Some(node) = stack.pop() {
            let (is_ws, name, is_text, is_element) = {
                let n = node.borrow();
                (n.is_whitespace, n.name.clone(), n.is_text(), n.is_element())
            };
            if is_ws {
                result.push(node);
                continue;
            }
            all_whitespace = false; // phew, we're not talking about whitespace
            if !elements.isset(&name) {
                // special case text
                // XXX One of these ought to be redundant or something
                if pcdata_allowed && is_text {
                    result.push(node);
                    continue;
                }
                // spill the child contents in
                // ToDo: Make configurable
                if is_element {
                    let n = node.borrow();
                    for c in n.children.iter().rev() {
                        stack.push(c.clone());
                    }
                }
                continue;
            }
            result.push(node);
        }
        if result.is_empty() {
            return ChildResult::False;
        }
        if all_whitespace {
            self.whitespace.set(true);
            return ChildResult::False;
        }
        ChildResult::Nodes(result)
    }
}

impl ChildDef for Required {
    fn type_(&self) -> &str {
        "required"
    }
    fn allow_empty(&self) -> bool {
        false
    }
    fn elements(&self) -> PArray<bool> {
        self.elements.borrow().clone()
    }
    fn validate_children(&self, children: &[NodeRef], _config: &Config, _context: &Context) -> ChildResult {
        self.validate_required(children)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
