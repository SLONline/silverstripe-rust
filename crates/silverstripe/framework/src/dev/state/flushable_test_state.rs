//! `SilverStripe\Dev\State\FlushableTestState` – every Resettable class reset before each test,
//! every Flushable class flushed once (the classes the manifest lists; the Rust functions from the
//! registries of core::flushable and core::resettable)

use super::test_state::TestState;
use crate::core::class_info::ClassInfo;
use crate::core::{flushable, resettable};
use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::orm::DataStore;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\State\\FlushableTestState";

#[derive(Default)]
/// `FlushableTestState`: remembers whether the flush has run
pub struct FlushableTestState {
    flushed: bool,
}

impl TestState for FlushableTestState {
    fn set_up(&mut self, _test: &mut SapphireTest) {
        // Reset all resettables
        for resettable in ClassInfo::implementors_of("SilverStripe\\Core\\Resettable") {
            resettable::reset_class(&resettable);
        }
    }

    fn tear_down(&mut self, _test: &mut SapphireTest) {}

    fn set_up_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        if self.flushed {
            return;
        }
        self.flushed = true;
        // Flush all flushable records
        for class in ClassInfo::implementors_of("SilverStripe\\Core\\Flushable") {
            flushable::flush_class(&class);
        }
    }

    fn tear_down_once(&mut self, _class: &TestClass, _ds: &DataStore) {}

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
