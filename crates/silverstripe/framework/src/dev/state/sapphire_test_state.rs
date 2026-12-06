//! `SilverStripe\Dev\State\SapphireTestState` – the named test states (Injector property `States`,
//! _config/tests.yml), called in order on set up and in reverse order on tear down

use super::test_state::TestState;
use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::orm::DataStore;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\State\\SapphireTestState";

#[derive(Default)]
/// `SapphireTestState`: the named test states, in order
pub struct SapphireTestState {
    states: Vec<(String, Box<dyn TestState>)>,
}

impl SapphireTestState {
    /// The states of the framework's config, in its merge order (kerneltest is `Before: '*'`):
    /// kernel, globals, extensions, flushable, fixtures, logstate. requirements and ssviewer
    /// (View\Dev) and versioned are added by their crates with set_states().
    pub fn with_default_states() -> SapphireTestState {
        use super::*;
        let mut s = SapphireTestState::default();
        s.states = vec![
            ("kernel".into(), Box::new(kernel_test_state::KernelTestState::default()) as Box<dyn TestState>),
            ("globals".into(), Box::new(globals_test_state::GlobalsTestState::default())),
            ("extensions".into(), Box::new(extension_test_state::ExtensionTestState::default())),
            ("flushable".into(), Box::new(flushable_test_state::FlushableTestState::default())),
            ("fixtures".into(), Box::new(fixture_test_state::FixtureTestState::default())),
            ("logstate".into(), Box::new(logger_state::LoggerState)),
        ];
        s
    }

    /// getStates()
    pub fn get_states(&self) -> &[(String, Box<dyn TestState>)] {
        &self.states
    }

    /// getStateByName($name)
    pub fn get_state_by_name(&mut self, name: &str) -> Option<&mut Box<dyn TestState>> {
        self.states.iter_mut().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    /// getStateByClass($class)
    pub fn get_state_by_class(&mut self, class: &str) -> Option<&mut Box<dyn TestState>> {
        self.states.iter_mut().find(|(_, s)| s.class_name().eq_ignore_ascii_case(class)).map(|(_, s)| s)
    }

    /// The named state as its own type (getStateByName() and a type check)
    pub fn state<T: TestState>(&mut self, name: &str) -> Option<&mut T> {
        self.get_state_by_name(name).and_then(|s| s.as_any_mut().downcast_mut::<T>())
    }

    /// setStates(array $states)
    pub fn set_states(&mut self, states: Vec<(String, Box<dyn TestState>)>) -> &mut Self {
        self.states = states;
        self
    }

    /// A named state added, or replacing the one of that name (a merged `States` property)
    pub fn set_state(&mut self, name: &str, state: Box<dyn TestState>) -> &mut Self {
        match self.states.iter_mut().find(|(n, _)| n == name) {
            Some(s) => s.1 = state,
            None => self.states.push((name.to_string(), state)),
        }
        self
    }
}

impl TestState for SapphireTestState {
    fn set_up(&mut self, test: &mut SapphireTest) {
        for (_, state) in self.states.iter_mut() {
            state.set_up(test);
        }
    }

    fn tear_down(&mut self, test: &mut SapphireTest) {
        // Tear down in reverse order
        for (_, state) in self.states.iter_mut().rev() {
            state.tear_down(test);
        }
    }

    fn set_up_once(&mut self, class: &TestClass, ds: &DataStore) {
        for (_, state) in self.states.iter_mut() {
            state.set_up_once(class, ds);
        }
    }

    fn tear_down_once(&mut self, class: &TestClass, ds: &DataStore) {
        // Tear down in reverse order
        for (_, state) in self.states.iter_mut().rev() {
            state.tear_down_once(class, ds);
        }
    }

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
