//! `HTMLPurifier_ChildDef_List`: definition for list containers ul and ol.
//!
//! What does this do? The big thing is to handle ol/ul at the top level of list nodes, which should be
//! handled specially by /folding/ them into the previous list node. We generally shouldn't ever see ol/ul
//! nested inside a ul/ol; rather, we should see a list item for that.

use std::cell::Cell;

use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::{element, NodeRef};
use crate::php::{self, Level, PArray};

/// `HTMLPurifier_ChildDef_List`
#[derive(Default)]
pub struct List {
    /// `$whitespace`
    pub whitespace: Cell<bool>,
}

impl List {
    /// `new HTMLPurifier_ChildDef_List()`
    pub fn new() -> Self {
        List::default()
    }
}

impl ChildDef for List {
    fn type_(&self) -> &str {
        "list"
    }
    fn allow_empty(&self) -> bool {
        // `$allow_empty` is not declared (null)
        false
    }
    fn elements(&self) -> PArray<bool> {
        // lying a little bit, so that we can handle ul and ol ourselves
        // XXX: This whole business with 'wrap' is all a bit unsatisfactory
        PArray::lookup(["li", "ul", "ol"])
    }
    fn validate_children(&self, children: &[NodeRef], config: &Config, _context: &Context) -> ChildResult {
        // Flag for subclasses
        self.whitespace.set(false);
        // if there are no tokens, delete parent node
        if children.is_empty() {
            return ChildResult::False;
        }
        // if li is not allowed, delete parent node
        if !config.get_html_definition().info.has_s("li") {
            php::trigger_error("Cannot allow ul/ol without allowing li", Level::UserWarning);
            return ChildResult::False;
        }
        // the new set of children
        let mut result: Vec<NodeRef> = Vec::new();
        // a little sanity check to make sure it's not ALL whitespace
        let mut all_whitespace = true;
        let mut current_li: Option<NodeRef> = None;
        for node in children {
            if node.borrow().is_whitespace {
                result.push(node.clone());
                continue;
            }
            all_whitespace = false; // phew, we're not talking about whitespace
            if node.borrow().name == "li" {
                // good
                current_li = Some(node.clone());
                result.push(node.clone());
            } else {
                // we want to tuck this into the previous li
                // Invariant: we expect the node to be ol/ul
                // ToDo: Make this more robust in the case of not ol/ul by throwing it into the previous
                // li; see the original source for details
                let li = match &current_li {
                    Some(l) => l.clone(),
                    None => {
                        let l = element::new("li", PArray::new(), None, None, PArray::new());
                        result.push(l.clone());
                        current_li = Some(l.clone());
                        l
                    }
                };
                let mut l = li.borrow_mut();
                l.children.push(node.clone());
                l.empty = false; // XXX fascinating! Check for this error elsewhere ToDo
            }
        }
        if result.is_empty() {
            return ChildResult::False;
        }
        if all_whitespace {
            return ChildResult::False;
        }
        ChildResult::Nodes(result)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
