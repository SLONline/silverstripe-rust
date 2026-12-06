//! SilverStripe\Dev\Command\ConfigAudit – `sake config:audit` / `dev/config/audit`. Listed like in
//! PHP; the port has no YAML config manifest to audit, so running it reports that.

use super::dev_command::{DevCommand, Input, FAILURE};
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;

/// `ConfigAudit`: the `config:audit` command (reports that the port has no YAML config manifest)
pub struct ConfigAudit;

impl PolyCommand for ConfigAudit {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "CAN_DEV_CONFIG"]
    }

    fn get_name(&self) -> String {
        "config:audit".into()
    }

    fn get_description(&self) -> String {
        "Find configuration properties that are not defined (or inherited) by their respective classes".into()
    }

    fn get_title(&self) -> String {
        "Configuration".into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.dev_command_run(ds, input, output)
    }
}

impl DevCommand for ConfigAudit {
    fn get_heading(&self, _ds: &DataStore) -> String {
        "Missing configuration property definitions".into()
    }

    fn execute(&self, _ds: &DataStore, _input: &Input, output: &mut PolyOutput) -> i32 {
        output.writeln(&["<error>config:audit is not available in ss-rust (no YAML config manifest)</>"]);
        FAILURE
    }
}
