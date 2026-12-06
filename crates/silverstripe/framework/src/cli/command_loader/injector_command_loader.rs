//! `SilverStripe\Cli\CommandLoader\InjectorCommandLoader` – the commands of `Sake.commands`
//! (`navigate`), created through the Injector; a PolyCommand would be wrapped. The Rust commands are
//! compiled in, so a class in the config is matched against the known ones.

use std::cell::OnceCell;

use ::config::collections::config_collection_interface::Exclude;
use ::config::value::ConfigValue;

use super::{CommandLoaderInterface, LoadedCommand};
use crate::core::config::config::Config;

const SAKE: &str = "SilverStripe\\Cli\\Sake";
const NAVIGATE_COMMAND: &str = "SilverStripe\\Cli\\Command\\NavigateCommand";

/// `InjectorCommandLoader`: loads the commands configured in `Sake.commands`.
#[derive(Default)]
pub struct InjectorCommandLoader {
    /// private $commands: name => command (the class), private $commandAliases (no Rust command
    /// has aliases)
    commands: OnceCell<Result<Vec<(String, String)>, String>>,
}

impl InjectorCommandLoader {
    /// `__construct()`: commands are read from config lazily on first use.
    pub fn new() -> InjectorCommandLoader {
        InjectorCommandLoader::default()
    }

    /// The command a `Sake.commands` class makes: its name (getName())
    fn command_name(class: &str) -> Result<String, String> {
        if class.eq_ignore_ascii_case(NAVIGATE_COMMAND) {
            return Ok("navigate".into());
        }
        // Injector::inst()->create($class) of a class with no Rust command
        Err(format!("Class {class} does not exist"))
    }

    /// initCommands(): `Sake.commands` (a null entry unsets one)
    fn init_commands(&self) -> &Result<Vec<(String, String)>, String> {
        self.commands.get_or_init(|| {
            let classes = match Config::inst().get(SAKE, Some("commands"), Exclude::Flags(0)) {
                Some(ConfigValue::Array(a)) => a.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
                _ => vec![ConfigValue::Str(NAVIGATE_COMMAND.into())],
            };
            let mut commands = vec![];
            for class in classes {
                if class.is_null() {
                    // Allow unsetting commands via yaml
                    continue;
                }
                let class = class.to_php_string();
                let name = Self::command_name(&class)?;
                if name.is_empty() {
                    return Err(format!("The command defined in \"{class}\" cannot have an empty name."));
                }
                commands.push((name, class));
            }
            Ok(commands)
        })
    }
}

impl CommandLoaderInterface for InjectorCommandLoader {
    fn get(&self, name: &str) -> Result<LoadedCommand, String> {
        if !self.has(name) {
            return Err(format!("Command \"{name}\" does not exist."));
        }
        Ok(LoadedCommand::Navigate)
    }

    fn has(&self, name: &str) -> bool {
        self.init_commands().as_ref().is_ok_and(|c| c.iter().any(|(n, _)| n == name))
    }

    fn get_names(&self) -> Vec<String> {
        self.init_commands().as_ref().map(|c| c.iter().map(|(n, _)| n.clone()).collect()).unwrap_or_default()
    }
}
