//! SilverStripe\Cli\Command\PolyCommandCliWrapper – a PolyCommand as a Symfony console command

use crate::cli::console::{ConsoleCommand, Input};
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;

/// `PolyCommandCliWrapper`: runs a `PolyCommand` as a console command.
pub struct PolyCommandCliWrapper {
    /// The wrapped command.
    pub command: Box<dyn PolyCommand>,
    /// the legacy `dev/…` name
    pub alias: Option<String>,
}

impl PolyCommandCliWrapper {
    /// `__construct($command, $alias)`
    pub fn new(command: Box<dyn PolyCommand>, alias: Option<String>) -> Self {
        PolyCommandCliWrapper { command, alias }
    }

    /// configure(): name, aliases, description, the command's options, help
    pub fn console_command(&self) -> ConsoleCommand {
        ConsoleCommand {
            name: self.command.get_name(),
            aliases: self.alias.iter().cloned().collect(),
            description: self.command.get_description(),
            help: self.command.get_help(),
            hidden: false,
            options: self.command.get_options(),
            arguments: vec![],
            lazy: true,
        }
    }

    /// execute(): the command's run() with a PolyOutput in ANSI format
    pub fn execute(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.command.run(ds, input, output)
    }
}
