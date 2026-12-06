//! SilverStripe\Tasks\GarbageCollectionTask – `sake tasks:LoginSessionGarbageCollectionTask`

use crate::cli::console::Input;
use crate::dev::build_task::BuildTask;
use crate::dev::command::dev_command::{FAILURE, SUCCESS};
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;
use crate::session_manager::services::garbage_collection_service::GarbageCollectionService;

/// `SilverStripe\Tasks\GarbageCollectionTask`: runs the GarbageCollectionService.
pub struct GarbageCollectionTask;

impl PolyCommand for GarbageCollectionTask {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "BUILDTASK_CAN_RUN"]
    }

    fn get_name(&self) -> String {
        crate::dev::build_task::task_name(self)
    }

    fn get_description(&self) -> String {
        "Removes expired login sessions and \"remember me\" hashes from the database".into()
    }

    fn get_title(&self) -> String {
        self.title().into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.build_task_run(ds, input, output)
    }
}

impl BuildTask for GarbageCollectionTask {
    fn class_name(&self) -> &'static str {
        "SilverStripe\\Tasks\\GarbageCollectionTask"
    }

    fn command_name(&self) -> &'static str {
        "LoginSessionGarbageCollectionTask"
    }

    fn title(&self) -> &'static str {
        "Login Session Garbage Collection Task"
    }

    fn execute(&self, ds: &DataStore, _input: &Input, _output: &mut PolyOutput) -> i32 {
        match GarbageCollectionService::collect(ds) {
            Ok(()) => SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                FAILURE
            }
        }
    }
}
