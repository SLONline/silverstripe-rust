//! `SilverStripe\View\Dev\SSViewerTestState`: each test starts with the configured themes, the configured hash
//! link rewriting and the configured ContentNegotiator

use crate::control::content_negotiator::ContentNegotiator;
use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::dev::state::test_state::TestState;
use crate::orm::DataStore;
use crate::view::ss_viewer;

/// `SSViewerTestState`: resets themes, hash link rewriting and the ContentNegotiator for each test.
#[derive(Default)]
pub struct SSViewerTestState;

/// The PHP class name `SilverStripe\View\Dev\SSViewerTestState`.
pub const CLASS: &str = "SilverStripe\\View\\Dev\\SSViewerTestState";

impl SSViewerTestState {
    /// the body of setUp (needs no SapphireTest)
    pub fn reset() {
        ss_viewer::set_themes(vec![]);
        ss_viewer::set_rewrite_hash_links_default(None);
        ContentNegotiator::set_enabled(None);
    }
}

impl TestState for SSViewerTestState {
    fn set_up(&mut self, _test: &mut SapphireTest) {
        Self::reset();
    }

    fn tear_down(&mut self, _test: &mut SapphireTest) {}

    fn set_up_once(&mut self, _class: &TestClass, _ds: &DataStore) {}

    fn tear_down_once(&mut self, _class: &TestClass, _ds: &DataStore) {}

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
