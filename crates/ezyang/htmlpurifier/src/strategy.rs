//! `HTMLPurifier_Strategy`: supertype for classes that define a strategy for modifying/purifying tokens.
//!
//! While HTMLPurifier's core purpose is fixing HTML into something proper, strategies provide plug and
//! play functionality, letting the user decide what strategies they want for which situation.

pub mod composite;
pub mod core;
pub mod fix_nesting;
pub mod make_well_formed;
pub mod remove_foreign_elements;
pub mod validate_attributes;

use crate::config::Config;
use crate::context::Context;
use crate::token::TokenRef;

/// `HTMLPurifier_Strategy` (abstract)
pub trait Strategy {
    /// Executes the strategy on the tokens.
    fn execute(&mut self, tokens: Vec<TokenRef>, config: &Config, context: &Context) -> Vec<TokenRef>;
}
