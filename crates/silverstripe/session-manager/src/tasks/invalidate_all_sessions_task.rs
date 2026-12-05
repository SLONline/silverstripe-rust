//! `SilverStripe\SessionManager\Tasks\InvalidateAllSessionsTask` (BuildTask `InvalidateAllSessions`)

use framework::orm::DataStore;

pub struct InvalidateAllSessionsTask;

impl InvalidateAllSessionsTask {
    pub const COMMAND_NAME: &'static str = "InvalidateAllSessions";
    pub const TITLE: &'static str = "Invalidate All Login Sessions Task";
    pub const DESCRIPTION: &'static str = "Removes all login sessions and \"remember me\" hashes (including yours) from the database";

    /// execute(): `LoginSession::get()->removeAll()`, `RememberLoginHash::get()->removeAll()`
    pub fn execute(&self, store: &DataStore) -> i32 {
        for table in ["LoginSession", "RememberLoginHash"] {
            let _ = store.prepared_exec(&format!("DELETE FROM \"{table}\""), &[]);
        }
        0
    }
}
