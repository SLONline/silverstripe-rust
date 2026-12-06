//! `HTMLPurifier_Strategy_ValidateAttributes`: validate all attributes in the tokens.

use crate::attr_validator::AttrValidator;
use crate::config::Config;
use crate::context::Context;
use crate::strategy::Strategy;
use crate::token::TokenRef;

/// `HTMLPurifier_Strategy_ValidateAttributes`
#[derive(Default)]
pub struct ValidateAttributes;

impl Strategy for ValidateAttributes {
    fn execute(&mut self, tokens: Vec<TokenRef>, config: &Config, context: &Context) -> Vec<TokenRef> {
        // setup validator
        let validator = AttrValidator::new();

        context.current_token.register(None);

        for token in &tokens {
            context.current_token.set(Some(token.clone()));
            // only process tokens that have attributes,
            //   namely start and empty tags
            {
                let t = token.borrow();
                if !t.is_start() && !t.is_empty() {
                    continue;
                }
                // skip tokens that are armored
                if t.armor.get_s("ValidateAttributes").copied().unwrap_or(false) {
                    continue;
                }
            }
            // note that we have no facilities here for removing tokens
            validator.validate_token(token, config, context);
        }
        context.current_token.destroy();
        tokens
    }
}
