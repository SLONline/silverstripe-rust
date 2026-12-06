//! SilverStripe\SessionManager\Tasks\InvalidateAllSessionsTask – `sake tasks:InvalidateAllSessions`

use crate::cli::console::Input;
use crate::dev::build_task::BuildTask;
use crate::dev::command::dev_command::{FAILURE, SUCCESS};
use crate::orm::data_list::DataList;
use crate::orm::data_object::OrmError;
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;
/// LoginSession (the model lives in the session-manager crate)
const LOGIN_SESSION: &str = "SilverStripe\\SessionManager\\Models\\LoginSession";
use crate::security::remember_login_hash::CLASS as REMEMBER_LOGIN_HASH;

/// `SilverStripe\SessionManager\Tasks\InvalidateAllSessionsTask`: logs out every user (deletes all login sessions and login hashes).
pub struct InvalidateAllSessionsTask;

/// DataList::removeAll(): delete() every record
fn remove_all(ds: &DataStore, class: &str) -> Result<(), OrmError> {
    for mut record in DataList::create(class).to_vec(ds)? {
        record.delete(ds)?;
    }
    Ok(())
}

impl PolyCommand for InvalidateAllSessionsTask {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "BUILDTASK_CAN_RUN"]
    }

    fn get_name(&self) -> String {
        crate::dev::build_task::task_name(self)
    }

    fn get_description(&self) -> String {
        "Removes all login sessions and \"remember me\" hashes (including yours) from the database".into()
    }

    fn get_title(&self) -> String {
        self.title().into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.build_task_run(ds, input, output)
    }
}

impl BuildTask for InvalidateAllSessionsTask {
    fn class_name(&self) -> &'static str {
        "SilverStripe\\SessionManager\\Tasks\\InvalidateAllSessionsTask"
    }

    fn command_name(&self) -> &'static str {
        "InvalidateAllSessions"
    }

    fn title(&self) -> &'static str {
        "Invalidate All Login Sessions Task"
    }

    fn execute(&self, ds: &DataStore, _input: &Input, _output: &mut PolyOutput) -> i32 {
        match remove_all(ds, LOGIN_SESSION).and_then(|_| remove_all(ds, REMEMBER_LOGIN_HASH)) {
            Ok(()) => SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                FAILURE
            }
        }
    }
}
