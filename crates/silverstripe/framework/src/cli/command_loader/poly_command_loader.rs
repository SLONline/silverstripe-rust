//! `SilverStripe\Cli\CommandLoader\PolyCommandLoader` – the abstract loader of PolyCommands:
//! getCommands() gives alias => command; a command that can run in the CLI is listed under its own
//! name, with the alias as a second name when it differs. Each get() makes a new command, wrapped in
//! a PolyCommandCliWrapper.

use std::cell::OnceCell;

use super::{CommandLoaderInterface, LoadedCommand};
use crate::cli::command::poly_command_cli_wrapper::PolyCommandCliWrapper;
use crate::poly_execution::poly_command::PolyCommand;

/// getCommands(): alias => a new instance of the command class
pub type GetCommands = Box<dyn Fn() -> Vec<(String, Box<dyn PolyCommand>)>>;

#[derive(Clone, Debug)]
struct Info {
    /// the alias getCommands() lists the class under (stands in for 'class')
    key: String,
    /// 'alias': null when it is the command's name
    alias: Option<String>,
}

/// `PolyCommandLoader`: the base loader of `PolyCommand`s, built over a `getCommands()` closure.
pub struct PolyCommandLoader {
    get_commands: GetCommands,
    /// private $commands / $commandAliases (built once)
    commands: OnceCell<(Vec<(String, Info)>, Vec<(String, Info)>)>,
}

impl PolyCommandLoader {
    /// a loader over the getCommands() of a subclass
    pub fn new(get_commands: GetCommands) -> PolyCommandLoader {
        PolyCommandLoader { get_commands, commands: OnceCell::new() }
    }

    /// initCommands()
    fn init_commands(&self) -> &(Vec<(String, Info)>, Vec<(String, Info)>) {
        self.commands.get_or_init(|| {
            let mut commands = vec![];
            let mut aliases = vec![];
            for (alias, class) in (self.get_commands)() {
                if !class.can_run_in_cli() {
                    continue;
                }
                let command_name = class.get_name();
                let has_alias = alias != command_name;
                set(&mut commands, command_name, Info { key: alias.clone(), alias: has_alias.then(|| alias.clone()) });
                if has_alias {
                    set(&mut aliases, alias.clone(), Info { key: alias.clone(), alias: Some(alias) });
                }
            }
            (commands, aliases)
        })
    }

    /// get($name) as the wrapper
    pub fn get_wrapper(&self, name: &str) -> Result<PolyCommandCliWrapper, String> {
        if !self.has(name) {
            return Err(format!("Command \"{name}\" does not exist."));
        }
        let (commands, aliases) = self.init_commands();
        let info = commands.iter().chain(aliases.iter()).find(|(n, _)| n == name).map(|(_, i)| i.clone()).expect("has()");
        // $commandClass::create()
        let poly_command = (self.get_commands)().into_iter().find(|(k, _)| *k == info.key).map(|(_, c)| c).expect("listed command");
        Ok(PolyCommandCliWrapper::new(poly_command, info.alias))
    }
}

/// `$array[$key] = $value` keeping the first position of the key
fn set(list: &mut Vec<(String, Info)>, key: String, value: Info) {
    match list.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = value,
        None => list.push((key, value)),
    }
}

impl CommandLoaderInterface for PolyCommandLoader {
    fn get(&self, name: &str) -> Result<LoadedCommand, String> {
        self.get_wrapper(name).map(LoadedCommand::Poly)
    }

    fn has(&self, name: &str) -> bool {
        let (commands, aliases) = self.init_commands();
        commands.iter().chain(aliases.iter()).any(|(n, _)| n == name)
    }

    fn get_names(&self) -> Vec<String> {
        self.init_commands().0.iter().map(|(n, _)| n.clone()).collect()
    }
}
