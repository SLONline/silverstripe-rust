//! `HTMLPurifier_ChildDef`: defines allowed child nodes and validates nodes against it.

pub mod chameleon;
pub mod custom;
pub mod empty;
pub mod list;
pub mod optional;
pub mod required;
pub mod strict_blockquote;
pub mod table;

use std::any::Any;
use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::node::NodeRef;
use crate::php::PArray;

/// A shared child definition
pub type ChildDefRef = Rc<dyn ChildDef>;

/// What `validateChildren()` returns
#[derive(Clone)]
pub enum ChildResult {
    /// false: remove the parent node
    False,
    /// true: leave the children as they are
    True,
    /// a new list of children
    Nodes(Vec<NodeRef>),
}

/// `HTMLPurifier_ChildDef` (abstract)
pub trait ChildDef: Any {
    /// Type of child definition, usually right-most part of class name lowercase. Used occasionally in
    /// terms of context.
    fn type_(&self) -> &str;
    /// Indicates whether or not an empty array of children is okay.
    ///
    /// This is necessary for redundant checking when changes affecting a child node may cause a parent node
    /// to now be disallowed.
    fn allow_empty(&self) -> bool;
    /// Lookup array of all elements that this definition could possibly allow.
    fn elements(&self) -> PArray<bool>;
    /// Get all possible elements
    fn get_allowed_elements(&self, _config: &Config) -> PArray<bool> {
        self.elements()
    }
    /// Validates nodes according to definition and returns modification.
    fn validate_children(&self, children: &[NodeRef], config: &Config, context: &Context) -> ChildResult;
    /// for downcasting
    fn as_any(&self) -> &dyn Any;
}
