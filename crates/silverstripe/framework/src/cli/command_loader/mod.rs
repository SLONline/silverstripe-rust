//! SilverStripe\Cli\CommandLoader

pub mod array_command_loader;
pub mod dev_command_loader;
pub mod dev_task_loader;
pub mod injector_command_loader;
pub mod poly_command_loader;

use crate::cli::command::poly_command_cli_wrapper::PolyCommandCliWrapper;

/// A command a loader gives (Symfony Command): a wrapped PolyCommand, or `navigate`
pub enum LoadedCommand {
    /// A `PolyCommand` wrapped for the console.
    Poly(PolyCommandCliWrapper),
    /// The `navigate` command (`NavigateCommand`).
    Navigate,
}

/// Symfony\Component\Console\CommandLoader\CommandLoaderInterface
pub trait CommandLoaderInterface {
    /// get(string $name): CommandNotFoundException when there is no such command
    fn get(&self, name: &str) -> Result<LoadedCommand, String>;
    /// has(string $name)
    fn has(&self, name: &str) -> bool;
    /// getNames()
    fn get_names(&self) -> Vec<String>;
}
