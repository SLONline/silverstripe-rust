//! `HTMLPurifier_Definition`: super-class for definition datatype objects, implements serialization
//! functions for the class.

use crate::config::Config;

/// The state every definition shares (`$setup`, `$optimized`, `$type`).
#[derive(Clone, Debug, Default)]
pub struct DefinitionBase {
    /// Has setup() been called yet?
    pub setup: bool,
    /// If true, write out the final definition object to the cache after setup. None means unknown.
    pub optimized: Option<bool>,
    /// What type of definition is it?
    pub type_: &'static str,
}

/// `HTMLPurifier_Definition` (abstract)
pub trait Definition: Clone + 'static {
    /// `new` (the definition type's constructor)
    fn create() -> Self;
    /// the shared state
    fn base(&self) -> &DefinitionBase;
    /// the shared state, mutable
    fn base_mut(&mut self) -> &mut DefinitionBase;
    /// Sets up the definition object into the final form, something not done by the constructor
    fn do_setup(&mut self, config: &Config);
    /// Setup function that aborts if already setup
    fn setup(&mut self, config: &Config) {
        if self.base().setup {
            return;
        }
        self.base_mut().setup = true;
        self.do_setup(config);
    }
}
