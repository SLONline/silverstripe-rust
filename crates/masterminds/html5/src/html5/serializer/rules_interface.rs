//! Masterminds\HTML5\Serializer\RulesInterface (interface)

use super::traverser::Traverser;
use crate::dom::{Dom, NodeId};

/// Output rules the Traverser calls for each node type. The Traverser is passed to every
/// callback (PHP keeps it in a property set by setTraverser()).
pub trait RulesInterface {
    fn document(&mut self, traverser: &Traverser, dom: &Dom, node: NodeId);
    fn element(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    fn text(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    fn cdata(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    fn comment(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    fn processor_instruction(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
}
