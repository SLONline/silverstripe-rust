//! `HTMLPurifier_ChildDef_Chameleon`: definition that uses different definitions depending on context.
//!
//! The del and ins tags are notable because they allow different types of elements depending on whether
//! or not they're in a block or inline context. Chameleon allows this behavior to happen by using two
//! different definitions depending on context. While this somewhat generalized, it is specifically
//! intended for those two tags.

use crate::child_def::optional::Optional;
use crate::child_def::required::Elements;
use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::NodeRef;
use crate::php::PArray;

/// `HTMLPurifier_ChildDef_Chameleon`
pub struct Chameleon {
    /// Instance of the definition object to use when inline. Usually stricter.
    pub inline: Optional,
    /// Instance of the definition object to use when block.
    pub block: Optional,
}

impl Chameleon {
    /// `new HTMLPurifier_ChildDef_Chameleon($inline, $block)`: content models for inline and block
    /// contexts
    pub fn new(inline: Elements, block: Elements) -> Self {
        Chameleon { inline: Optional::new(inline), block: Optional::new(block) }
    }
}

impl ChildDef for Chameleon {
    fn type_(&self) -> &str {
        "chameleon"
    }
    fn allow_empty(&self) -> bool {
        // `$allow_empty` is not declared (null)
        false
    }
    fn elements(&self) -> PArray<bool> {
        self.block.elements()
    }
    fn validate_children(&self, children: &[NodeRef], _config: &Config, context: &Context) -> ChildResult {
        if context.is_inline.get() == false {
            self.block.validate_optional(children)
        } else {
            self.inline.validate_optional(children)
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
