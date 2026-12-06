//! `Masterminds\HTML5\Serializer\RulesInterface` (interface)

use super::traverser::Traverser;
use crate::dom::{Dom, NodeId};

/// Output rules the Traverser calls for each node type. The Traverser is passed to every
/// callback (PHP keeps it in a property set by setTraverser()).
pub trait RulesInterface {
    /// RulesInterface::document().
    fn document(&mut self, traverser: &Traverser, dom: &Dom, node: NodeId);
    /// RulesInterface::element().
    fn element(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    /// RulesInterface::text().
    fn text(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    /// RulesInterface::cdata().
    fn cdata(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    /// RulesInterface::comment().
    fn comment(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
    /// RulesInterface::processorInstruction().
    fn processor_instruction(&mut self, traverser: &Traverser, dom: &Dom, ele: NodeId);
}
