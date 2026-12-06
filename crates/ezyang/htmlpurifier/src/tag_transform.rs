//! `HTMLPurifier_TagTransform`: defines a mutation of an obsolete tag into a valid tag.

pub mod font;
pub mod simple;

use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::token::Token;

/// A shared tag transformation
pub type TagTransformRef = Rc<dyn TagTransform>;

/// `HTMLPurifier_TagTransform` (abstract)
pub trait TagTransform {
    /// Tag name to transform the tag to.
    fn transform_to(&self) -> &str;
    /// Transforms the obsolete tag into the valid tag (a modified copy of the token).
    fn transform(&self, tag: &Token, config: &Config, context: &Context) -> Token;
}
