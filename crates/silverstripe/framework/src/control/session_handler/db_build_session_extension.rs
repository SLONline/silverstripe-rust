//! SilverStripe\Control\SessionHandler\DbBuildSessionExtension – dev/build (and testsession) create the
//! table of DatabaseSessionHandler when it is the session save handler

use super::database_session_handler::DatabaseSessionHandler;
use super::SessionHandlerInterface;
use crate::control::session::Session;
use crate::orm::db::DB;
use crate::orm::DataStore;
use crate::poly_execution::poly_output::{Format, PolyOutput, Verbosity, LIST_UNORDERED};

/// `SilverStripe\Control\SessionHandler\DbBuildSessionExtension`.
pub struct DbBuildSessionExtension;

impl DbBuildSessionExtension {
    /// onAfterStartTestSession()
    pub fn on_after_start_test_session(db: &DataStore) {
        let mut handler = Session::get_save_handler();
        if Self::get_session_handler(&mut handler).is_none() {
            return;
        }
        let format = if DB::is_cli() { Format::Ansi } else { Format::Html };
        let mut output = PolyOutput::new(format, Verbosity::Quiet, false);
        output.start_list(LIST_UNORDERED);
        DatabaseSessionHandler::require_table_in(db);
        output.stop_list();
    }

    /// onAfterBuild($output)
    pub fn on_after_build(db: &DataStore, output: &mut PolyOutput) {
        let mut handler = Session::get_save_handler();
        if Self::get_session_handler(&mut handler).is_none() {
            return;
        }
        output.writeln(&["<options=bold>Creating table for session data</>"]);
        output.start_list(LIST_UNORDERED);
        DatabaseSessionHandler::require_table_in(db);
        output.stop_list();
        output.writeln(&["<options=bold>session database build completed!</>", ""]);
    }

    /// getSessionHandler(): the save handler when it is a DatabaseSessionHandler
    fn get_session_handler(handler: &mut Option<Box<dyn SessionHandlerInterface>>) -> Option<&mut DatabaseSessionHandler> {
        handler.as_mut()?.as_database_session_handler()
    }
}
