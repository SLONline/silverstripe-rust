//! `SilverStripe\SessionManager\Tasks\InvalidateAllSessionsTask` (BuildTask `InvalidateAllSessions`)

use framework::orm::DataStore;

/// `InvalidateAllSessionsTask`: the BuildTask that removes every login session and "remember me" hash.
pub struct InvalidateAllSessionsTask;

impl InvalidateAllSessionsTask {
    /// `$commandName`.
    pub const COMMAND_NAME: &'static str = "InvalidateAllSessions";
    /// `$title`.
    pub const TITLE: &'static str = "Invalidate All Login Sessions Task";
    /// ``$description``.
    pub const DESCRIPTION: &'static str = "Removes all login sessions and \"remember me\" hashes (including yours) from the database";

    /// execute(): `LoginSession::get()->removeAll()`, `RememberLoginHash::get()->removeAll()`
    pub fn execute(&self, store: &DataStore) -> i32 {
        for table in ["LoginSession", "RememberLoginHash"] {
            let _ = store.prepared_exec(&format!("DELETE FROM \"{table}\""), &[]);
        }
        0
    }
}
