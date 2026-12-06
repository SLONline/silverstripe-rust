//! `SilverStripe\Dev\State\GlobalsTestState` – the environment variables (Environment::getVariables())
//! restored after every test and every test class

use std::collections::HashMap;

use super::test_state::TestState;
use crate::core::environment::Environment;
use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\State\\GlobalsTestState";

#[derive(Default)]
/// `GlobalsTestState`: the backed up environment variables
pub struct GlobalsTestState {
    /// Var backed up for the class
    static_vars: HashMap<String, PhpValue>,
    /// Vars backed up for the test
    vars: HashMap<String, PhpValue>,
}

impl TestState for GlobalsTestState {
    fn set_up(&mut self, _test: &mut SapphireTest) {
        self.vars = Environment::get_variables();
    }

    fn tear_down(&mut self, _test: &mut SapphireTest) {
        Environment::set_variables(self.vars.clone());
    }

    fn set_up_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        self.static_vars = Environment::get_variables();
    }

    fn tear_down_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        Environment::set_variables(self.static_vars.clone());
    }

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
