//! `SilverStripe\Assets\Dev\Tasks\InterventionBackendCacheFlushTask` – clears the
//! `InterventionBackend_Manipulations` cache. The Rust image backend (gd.rs / image_manipulation.rs)
//! keeps no manipulation cache between requests, so there is nothing to clear.

use framework::cli::console::Input;
use framework::dev::build_task::BuildTask;
use framework::dev::command::dev_command::SUCCESS;
use framework::orm::DataStore;
use framework::poly_execution::poly_command::PolyCommand;
use framework::poly_execution::poly_output::PolyOutput;

/// `SilverStripe\Assets\Dev\Tasks\InterventionBackendCacheFlushTask`
pub struct InterventionBackendCacheFlushTask;

impl PolyCommand for InterventionBackendCacheFlushTask {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "BUILDTASK_CAN_RUN"]
    }

    fn get_name(&self) -> String {
        framework::dev::build_task::task_name(self)
    }

    fn get_description(&self) -> String {
        "Clears caches for InterventionBackend".into()
    }

    fn get_title(&self) -> String {
        self.title().into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.build_task_run(ds, input, output)
    }
}

impl BuildTask for InterventionBackendCacheFlushTask {
    fn class_name(&self) -> &'static str {
        "SilverStripe\\Assets\\Dev\\Tasks\\InterventionBackendCacheFlushTask"
    }

    fn command_name(&self) -> &'static str {
        "InterventionBackendCacheFlushTask"
    }

    fn title(&self) -> &'static str {
        "Clear InterventionBackend cache"
    }

    fn execute(&self, _ds: &DataStore, _input: &Input, _output: &mut PolyOutput) -> i32 {
        // (new InterventionBackend())->getCache()->clear()
        SUCCESS
    }
}
