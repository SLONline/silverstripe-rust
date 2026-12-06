//! `SilverStripe\Dev\State\TestState` (interface) – helps SapphireTest set up and tear down the
//! global state of a test (`setUp`/`tearDown`) and of a test class (`setUpOnce`/`tearDownOnce`).
//! The class methods get the test class's static configuration and the database connection
//! (DB::get_conn() of PHP).

use std::any::Any;

use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::orm::DataStore;

/// `TestState`: sets up and tears down the global state of a test and of a test class
pub trait TestState: Any {
    /// setUp(SapphireTest $test)
    fn set_up(&mut self, test: &mut SapphireTest);
    /// tearDown(SapphireTest $test)
    fn tear_down(&mut self, test: &mut SapphireTest);
    /// setUpOnce($class)
    fn set_up_once(&mut self, class: &TestClass, ds: &DataStore);
    /// tearDownOnce($class)
    fn tear_down_once(&mut self, class: &TestClass, ds: &DataStore);
    /// get_class($state)
    fn class_name(&self) -> &'static str;
    /// The state as `Any`, to downcast it to its concrete type
    fn as_any_mut(&mut self) -> &mut dyn Any;
}
