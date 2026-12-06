//! `SilverStripe\Tasks\GarbageCollectionTask` (BuildTask `LoginSessionGarbageCollectionTask`)

use framework::orm::DataStore;

use crate::services::garbage_collection_service::GarbageCollectionService;

/// `GarbageCollectionTask`: the BuildTask that runs the GarbageCollectionService.
pub struct GarbageCollectionTask;

impl GarbageCollectionTask {
    /// `$commandName`.
    pub const COMMAND_NAME: &'static str = "LoginSessionGarbageCollectionTask";
    /// `$title`.
    pub const TITLE: &'static str = "Login Session Garbage Collection Task";
    /// ``$description``.
    pub const DESCRIPTION: &'static str = "Removes expired login sessions and \"remember me\" hashes from the database";

    /// execute(): Command::SUCCESS
    pub fn execute(&self, store: &DataStore) -> i32 {
        GarbageCollectionService.collect(store);
        0
    }
}
