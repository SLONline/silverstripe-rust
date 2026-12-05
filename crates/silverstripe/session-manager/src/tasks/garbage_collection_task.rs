//! `SilverStripe\Tasks\GarbageCollectionTask` (BuildTask `LoginSessionGarbageCollectionTask`)

use framework::orm::DataStore;

use crate::services::garbage_collection_service::GarbageCollectionService;

pub struct GarbageCollectionTask;

impl GarbageCollectionTask {
    pub const COMMAND_NAME: &'static str = "LoginSessionGarbageCollectionTask";
    pub const TITLE: &'static str = "Login Session Garbage Collection Task";
    pub const DESCRIPTION: &'static str = "Removes expired login sessions and \"remember me\" hashes from the database";

    /// execute(): Command::SUCCESS
    pub fn execute(&self, store: &DataStore) -> i32 {
        GarbageCollectionService.collect(store);
        0
    }
}
