//! SilverStripe\Dev\Command\DevCommand – a PolyCommand of DevelopmentAdmin (`dev/*`)

pub use crate::cli::console::Input;
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::{terminal_width, PolyOutput};

/// Symfony Command::SUCCESS / FAILURE / INVALID
pub const SUCCESS: i32 = 0;
pub const FAILURE: i32 = 1;
pub const INVALID: i32 = 2;

pub trait DevCommand: PolyCommand {
    fn get_heading(&self, ds: &DataStore) -> String;
    fn execute(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32;

    /// DevCommand::run(): the heading (or title) underlined, then execute()
    fn dev_command_run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        let heading = self.get_heading(ds);
        let width = terminal_width();
        if !heading.is_empty() {
            let underline = "-".repeat(width.min(heading.len()));
            output.write_for_ansi(&[&format!("<options=bold>{heading}</>"), &underline], true);
            output.write_for_html(&[&format!("<h2>{heading}</h2>")], false);
        } else {
            let title = self.get_title();
            let underline = "-".repeat(width.min(title.len()));
            output.write_for_ansi(&[&format!("<options=bold>{title}</>"), &underline], true);
        }
        self.execute(ds, input, output)
    }
}
