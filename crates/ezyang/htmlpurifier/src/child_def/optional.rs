//! `HTMLPurifier_ChildDef_Optional`: definition that allows a set of elements, and allows no children.
//!
//! This is a hack to reuse code from HTMLPurifier_ChildDef_Required, really, one of them should have been
//! the parent class.

use crate::child_def::required::{Elements, Required};
use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::NodeRef;
use crate::php::PArray;

/// `HTMLPurifier_ChildDef_Optional` (extends Required)
pub struct Optional {
    /// the Required logic
    pub parent: Required,
}

impl Optional {
    /// `new HTMLPurifier_ChildDef_Optional($elements)`
    pub fn new(elements: Elements) -> Self {
        Optional { parent: Required::new(elements) }
    }
    /// the shared `validateChildren()`
    pub fn validate_optional(&self, children: &[NodeRef]) -> ChildResult {
        let result = self.parent.validate_required(children);
        // we assume that $children is not modified
        if let ChildResult::False = result {
            if children.is_empty() {
                return ChildResult::True;
            } else if self.parent.whitespace.get() {
                return ChildResult::Nodes(children.to_vec());
            } else {
                return ChildResult::Nodes(Vec::new());
            }
        }
        result
    }
}

impl ChildDef for Optional {
    fn type_(&self) -> &str {
        "optional"
    }
    fn allow_empty(&self) -> bool {
        true
    }
    fn elements(&self) -> PArray<bool> {
        self.parent.elements()
    }
    fn validate_children(&self, children: &[NodeRef], _config: &Config, _context: &Context) -> ChildResult {
        self.validate_optional(children)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
