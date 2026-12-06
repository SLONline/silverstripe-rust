//! `HTMLPurifier_Strategy_Core`: core strategy composed of the big four strategies.

use crate::config::Config;
use crate::context::Context;
use crate::strategy::composite::Composite;
use crate::strategy::fix_nesting::FixNesting;
use crate::strategy::make_well_formed::MakeWellFormed;
use crate::strategy::remove_foreign_elements::RemoveForeignElements;
use crate::strategy::validate_attributes::ValidateAttributes;
use crate::strategy::Strategy;
use crate::token::TokenRef;

/// `HTMLPurifier_Strategy_Core`
pub struct Core {
    composite: Composite,
}

impl Default for Core {
    fn default() -> Self {
        Self::new()
    }
}

impl Core {
    /// `new HTMLPurifier_Strategy_Core()`
    pub fn new() -> Self {
        Core {
            composite: Composite {
                strategies: vec![
                    Box::new(RemoveForeignElements),
                    Box::new(MakeWellFormed::default()),
                    Box::new(FixNesting),
                    Box::new(ValidateAttributes),
                ],
            },
        }
    }
}

impl Strategy for Core {
    fn execute(&mut self, tokens: Vec<TokenRef>, config: &Config, context: &Context) -> Vec<TokenRef> {
        self.composite.execute(tokens, config, context)
    }
}
