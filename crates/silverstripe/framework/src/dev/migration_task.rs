//! `SilverStripe\Dev\MigrationTask` – a BuildTask that migrates up (default) or down
//! (`--direction=down`)

use crate::cli::console::{Input, InputOption, OptionMode};
use crate::dev::build_task::BuildTask;
use crate::dev::command::dev_command::SUCCESS;
use crate::orm::DataStore;
use crate::poly_execution::poly_output::PolyOutput;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\MigrationTask";

/// `MigrationTask`: a BuildTask with an up() and a down() migration
pub trait MigrationTask: BuildTask {
    /// up()
    fn up(&self, ds: &DataStore);
    /// down()
    fn down(&self, ds: &DataStore);

    /// execute(): down() when the direction option is "down", else up()
    fn migration_execute(&self, ds: &DataStore, input: &Input, _output: &mut PolyOutput) -> i32 {
        if input.get_option_value("direction").as_deref() == Some("down") {
            self.down(ds);
        } else {
            self.up(ds);
        }
        SUCCESS
    }

    /// getOptions(): the required `direction` option
    fn migration_options(&self) -> Vec<InputOption> {
        vec![InputOption::new(
            "direction",
            None,
            OptionMode::Required,
            "\"up\" if migrating from old to new, \"down\" to revert a migration",
        )]
    }
}
