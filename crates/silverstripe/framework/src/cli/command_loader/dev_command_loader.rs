//! SilverStripe\Cli\CommandLoader\DevCommandLoader – the DevelopmentAdmin commands (PolyCommandLoader:
//! the command's own name, the `dev/…` path as its alias)

use super::poly_command_loader::PolyCommandLoader;
use crate::cli::command::poly_command_cli_wrapper::PolyCommandCliWrapper;
use crate::dev::development_admin::DevelopmentAdmin;

/// `DevCommandLoader`: loads the `DevelopmentAdmin` commands.
pub struct DevCommandLoader;

impl DevCommandLoader {
    /// the loader: getCommands() is DevelopmentAdmin::singleton()->getCommands()
    pub fn loader(created_database: Option<String>) -> PolyCommandLoader {
        PolyCommandLoader::new(Box::new(move || DevelopmentAdmin { created_database: created_database.clone() }.get_commands()))
    }

    /// every command of the loader, in its order
    pub fn get_commands(created_database: Option<String>) -> Vec<PolyCommandCliWrapper> {
        use super::CommandLoaderInterface;
        let loader = Self::loader(created_database);
        loader.get_names().iter().filter_map(|n| loader.get_wrapper(n).ok()).collect()
    }
}
