//! `HTMLPurifier_Strategy_Composite`: composite strategy that runs multiple strategies on tokens.

use crate::config::Config;
use crate::context::Context;
use crate::strategy::Strategy;
use crate::token::TokenRef;

/// `HTMLPurifier_Strategy_Composite`
#[derive(Default)]
pub struct Composite {
    /// List of strategies to run tokens through.
    pub strategies: Vec<Box<dyn Strategy>>,
}

impl Strategy for Composite {
    fn execute(&mut self, mut tokens: Vec<TokenRef>, config: &Config, context: &Context) -> Vec<TokenRef> {
        for strategy in self.strategies.iter_mut() {
            tokens = strategy.execute(tokens, config, context);
        }
        tokens
    }
}
