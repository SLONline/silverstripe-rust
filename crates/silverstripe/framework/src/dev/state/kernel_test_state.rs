//! `SilverStripe\Dev\State\KernelTestState` – a nested kernel for every test and test class.
//! Kernel::nest() nests the config and the injector (BaseKernel::nest()); the nested kernels are
//! counted, `reset()` is TestKernel::reset() and `activate()` makes the parent's config and injector
//! the active ones again (what popping the nested manifests does).

use super::test_state::TestState;
use crate::core::config::config::Config;
use crate::core::injector::injector::Injector;
use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::dev::test_kernel::TestKernel;
use crate::orm::DataStore;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\State\\KernelTestState";

#[derive(Default)]
/// `KernelTestState`: the count of nested kernels
pub struct KernelTestState {
    /// the kernels: the initial one and the nested ones ($kernels)
    kernels: usize,
}

impl KernelTestState {
    /// nest(): reset the state, then push a nested kernel
    fn nest(&mut self) {
        TestKernel::reset();
        Config::nest();
        Injector::nest();
        self.kernels += 1;
    }

    /// unnest(): pop the nested kernel, activate the parent and reset it
    fn unnest(&mut self) {
        if self.kernels > 1 {
            self.kernels -= 1;
            Injector::unnest();
            Config::unnest();
        }
        TestKernel::reset();
    }

    /// the nesting depth (count($kernels))
    pub fn depth(&self) -> usize {
        self.kernels
    }
}

impl TestState for KernelTestState {
    fn set_up(&mut self, _test: &mut SapphireTest) {
        self.nest();
    }

    fn tear_down(&mut self, _test: &mut SapphireTest) {
        self.unnest();
    }

    fn set_up_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        // If first run, get initial kernel
        if self.kernels == 0 {
            self.kernels = 1;
        }
        self.nest();
    }

    fn tear_down_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        self.unnest();
    }

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
