//! SilverStripe\Dev\Tasks\CleanupTestDatabasesTask – drops the leftover temporary test databases
//! (TempDatabase::deleteAll())

use crate::cli::console::Input;
use crate::dev::build_task::BuildTask;
use crate::dev::command::dev_command::SUCCESS;
use crate::orm::connect::db_schema_manager::DBSchemaManager;
use crate::orm::connect::my_sql_schema_manager::MySQLSchemaManager;
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;

/// `CleanupTestDatabasesTask`: the build task that deletes the temporary test databases
pub struct CleanupTestDatabasesTask;

impl CleanupTestDatabasesTask {
    /// TempDatabase::isDBTemp(): `{SS_DATABASE_PREFIX or ss_}tmpdb_<n>_<n>`
    pub fn is_db_temp(name: &str) -> bool {
        let prefix = std::env::var("SS_DATABASE_PREFIX").ok().filter(|p| !p.is_empty()).unwrap_or_else(|| "ss_".into());
        regex::Regex::new(&format!("(?i)^{}tmpdb_[0-9]+_[0-9]+$", regex::escape(&prefix))).unwrap().is_match(name)
    }
}

impl PolyCommand for CleanupTestDatabasesTask {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN"]
    }

    fn get_name(&self) -> String {
        crate::dev::build_task::task_name(self)
    }

    fn get_description(&self) -> String {
        "Cleans up leftover databases from aborted test executions (starting with ss_tmpdb)".into()
    }

    fn get_title(&self) -> String {
        self.title().into()
    }

    /// permissions_for_browser_execution: ALL_DEV_ADMIN / BUILDTASK_CAN_RUN are not enough
    fn can_run_in_browser(&self) -> bool {
        true
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.build_task_run(ds, input, output)
    }
}

impl BuildTask for CleanupTestDatabasesTask {
    fn class_name(&self) -> &'static str {
        "SilverStripe\\Dev\\Tasks\\CleanupTestDatabasesTask"
    }

    fn command_name(&self) -> &'static str {
        "CleanupTestDatabasesTask"
    }

    fn title(&self) -> &'static str {
        "Deletes all temporary test databases"
    }

    fn execute(&self, ds: &DataStore, _input: &Input, _output: &mut PolyOutput) -> i32 {
        // TempDatabase::deleteAll()
        let mut schema = MySQLSchemaManager::new(ds);
        for db_name in schema.database_list() {
            if Self::is_db_temp(&db_name) {
                schema.drop_database(&db_name);
                schema.alteration_message(&format!("Dropped database \"{db_name}\""), "deleted");
            }
        }
        SUCCESS
    }
}
