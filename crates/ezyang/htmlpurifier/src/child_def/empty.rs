//! `HTMLPurifier_ChildDef_Empty`: definition that disallows all elements.
//!
//! The kill-children method seems a bit backwards to me, but there's no harm in being too stringent: the
//! node is ensured to be empty, so presumably the parent node was empty to begin with.

use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::NodeRef;
use crate::php::PArray;

/// `HTMLPurifier_ChildDef_Empty`
#[derive(Default)]
pub struct Empty;

impl Empty {
    /// `new HTMLPurifier_ChildDef_Empty()`
    pub fn new() -> Self {
        Empty
    }
}

impl ChildDef for Empty {
    fn type_(&self) -> &str {
        "empty"
    }
    fn allow_empty(&self) -> bool {
        true
    }
    fn elements(&self) -> PArray<bool> {
        PArray::new()
    }
    fn validate_children(&self, _children: &[NodeRef], _config: &Config, _context: &Context) -> ChildResult {
        ChildResult::Nodes(Vec::new())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
