//! SilverStripe\Dev\Command\ConfigDump – `sake config:dump` / `dev/config`. Listed like in PHP; the
//! port has no YAML config manifest to dump, so running it reports that.

use super::dev_command::{DevCommand, Input, FAILURE};
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;

/// `ConfigDump`: the `config:dump` command (reports that the port has no YAML config manifest)
pub struct ConfigDump;

impl PolyCommand for ConfigDump {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "CAN_DEV_CONFIG"]
    }

    fn get_name(&self) -> String {
        "config:dump".into()
    }

    fn get_description(&self) -> String {
        "View the current config, useful for debugging".into()
    }

    fn get_title(&self) -> String {
        "Configuration".into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.dev_command_run(ds, input, output)
    }
}

impl DevCommand for ConfigDump {
    fn get_heading(&self, _ds: &DataStore) -> String {
        "Config manifest".into()
    }

    fn execute(&self, _ds: &DataStore, _input: &Input, output: &mut PolyOutput) -> i32 {
        output.writeln(&["<error>config:dump is not available in ss-rust (no YAML config manifest)</>"]);
        FAILURE
    }
}
