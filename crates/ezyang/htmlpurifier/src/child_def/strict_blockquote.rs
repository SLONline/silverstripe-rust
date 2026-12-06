//! `HTMLPurifier_ChildDef_StrictBlockquote`: takes the contents of blockquote when in strict and reformats
//! for validation.

use std::cell::{Cell, RefCell};

use crate::child_def::required::{Elements, Required};
use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::{element, NodeRef};
use crate::php::PArray;

/// `HTMLPurifier_ChildDef_StrictBlockquote` (extends Required)
pub struct StrictBlockquote {
    parent: Required,
    real_elements: RefCell<PArray<bool>>,
    fake_elements: RefCell<PArray<bool>>,
    init: Cell<bool>,
}

impl StrictBlockquote {
    /// `new HTMLPurifier_ChildDef_StrictBlockquote($elements)`
    pub fn new(elements: Elements) -> Self {
        StrictBlockquote {
            parent: Required::new(elements),
            real_elements: RefCell::new(PArray::new()),
            fake_elements: RefCell::new(PArray::new()),
            init: Cell::new(false),
        }
    }

    fn init(&self, config: &Config) {
        if !self.init.get() {
            let def = config.get_html_definition();
            // allow all inline elements
            *self.real_elements.borrow_mut() = self.parent.elements.borrow().clone();
            let mut fake = def.info_content_sets.get_s("Flow").cloned().unwrap_or_default();
            fake.set("#PCDATA", true);
            *self.fake_elements.borrow_mut() = fake;
            self.init.set(true);
        }
    }
}

impl ChildDef for StrictBlockquote {
    fn type_(&self) -> &str {
        "strictblockquote"
    }
    fn allow_empty(&self) -> bool {
        true
    }
    fn elements(&self) -> PArray<bool> {
        self.parent.elements()
    }
    fn get_allowed_elements(&self, config: &Config) -> PArray<bool> {
        self.init(config);
        self.fake_elements.borrow().clone()
    }
    fn validate_children(&self, children: &[NodeRef], config: &Config, _context: &Context) -> ChildResult {
        self.init(config);
        // trick the parent class into thinking it allows more
        *self.parent.elements.borrow_mut() = self.fake_elements.borrow().clone();
        let result = self.parent.validate_required(children);
        *self.parent.elements.borrow_mut() = self.real_elements.borrow().clone();
        let result = match result {
            ChildResult::False => return ChildResult::Nodes(Vec::new()),
            ChildResult::True => children.to_vec(),
            ChildResult::Nodes(n) => n,
        };
        let def = config.get_html_definition();
        let block_wrap_name = def.info_block_wrapper.clone();
        let mut block_wrap: Option<NodeRef> = None;
        let mut ret: Vec<NodeRef> = Vec::new();
        let elements = self.parent.elements.borrow();
        for node in result {
            let (is_text, is_ws, is_element, name) = {
                let n = node.borrow();
                (n.is_text(), n.is_whitespace, n.is_element(), n.name.clone())
            };
            if block_wrap.is_none() {
                if (is_text && !is_ws) || (is_element && !elements.isset(&name)) {
                    let w = element::new(&block_wrap_name, PArray::new(), None, None, PArray::new());
                    ret.push(w.clone());
                    block_wrap = Some(w);
                }
            } else if is_element && elements.isset(&name) {
                block_wrap = None;
            }
            match &block_wrap {
                Some(w) => w.borrow_mut().children.push(node),
                None => ret.push(node),
            }
        }
        ChildResult::Nodes(ret)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
