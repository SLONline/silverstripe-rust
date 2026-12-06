//! `SilverStripe\Dev\State\LoggerState` – the user logger's handlers replaced by a NullHandler for
//! every test (logging::set_null_handler)

use super::test_state::TestState;
use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::orm::DataStore;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\State\\LoggerState";

#[derive(Default)]
/// `LoggerState`
pub struct LoggerState;

impl TestState for LoggerState {
    fn set_up(&mut self, _test: &mut SapphireTest) {
        crate::logging::set_null_handler(true);
    }

    fn tear_down(&mut self, _test: &mut SapphireTest) {
        // noop
    }

    fn set_up_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        // noop
    }

    fn tear_down_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        // noop
    }

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
