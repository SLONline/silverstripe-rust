//! `HTMLPurifier_AttrDef_CSS_Composite`: allows multiple validators to attempt to validate attribute.
//!
//! Composite is just what it sounds like: a composite of many validators. This means that multiple
//! HTMLPurifier_AttrDef objects will have a whack at the string. If one of them passes, that's what is
//! returned. This is especially useful for CSS values, which often are a choice between an enumerated set
//! of predefined values or a flexible data type.

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_CSS_Composite`
#[derive(Clone)]
pub struct Composite {
    base: AttrDefBase,
    /// List of objects that may process strings.
    pub defs: Vec<AttrDefRef>,
}

impl Composite {
    /// `new HTMLPurifier_AttrDef_CSS_Composite($defs)`
    pub fn new(defs: Vec<AttrDefRef>) -> Self {
        Composite { base: AttrDefBase::default(), defs }
    }
}

impl AttrDef for Composite {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        for def in &self.defs {
            if let Some(r) = def.validate(string, config, context) {
                return Some(r);
            }
        }
        None
    }
}
