//! `Masterminds\HTML5\InstructionProcessor` (interface)

use crate::dom::{Dom, NodeId};

/// Handles processing instructions (`<?name data?>`) instead of inserting them into the DOM.
pub trait InstructionProcessor {
    /// process(\DOMElement $element, $name, $data): returns the new current element, or None
    /// to keep the current one.
    fn process(&mut self, dom: &mut Dom, element: NodeId, name: &str, data: &str) -> Option<NodeId>;
}
