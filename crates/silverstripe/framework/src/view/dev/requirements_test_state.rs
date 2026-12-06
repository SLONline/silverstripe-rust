//! `SilverStripe\View\Dev\RequirementsTestState`: each test gets a new Requirements backend, the previous one
//! comes back after it

use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::dev::state::test_state::TestState;
use crate::orm::DataStore;
use crate::view::requirements::{self, RequirementsBackend};

/// `RequirementsTestState`: swaps in a fresh Requirements backend for each test.
#[derive(Default)]
pub struct RequirementsTestState {
    /// `$backend`
    backend: Option<RequirementsBackend>,
}

/// The PHP class name `SilverStripe\View\Dev\RequirementsTestState`.
pub const CLASS: &str = "SilverStripe\\View\\Dev\\RequirementsTestState";

impl TestState for RequirementsTestState {
    fn set_up(&mut self, _test: &mut SapphireTest) {
        self.backend = requirements::backend().map(|b| b.borrow().clone());
        requirements::set_backend(RequirementsBackend::default());
    }

    fn tear_down(&mut self, _test: &mut SapphireTest) {
        if let Some(b) = self.backend.take() {
            requirements::set_backend(b);
        }
    }

    fn set_up_once(&mut self, _class: &TestClass, _ds: &DataStore) {}

    fn tear_down_once(&mut self, _class: &TestClass, _ds: &DataStore) {}

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
