//! Symfony\Component\Console\Descriptor\ApplicationDescription – the commands of an application
//! (or of one namespace), grouped by namespace

use super::descriptor::DescribedApplication;
use crate::cli::console::{extract_namespace, ConsoleCommand};

/// `ApplicationDescription::GLOBAL_NAMESPACE`: the id of commands without a namespace.
pub const GLOBAL_NAMESPACE: &str = "_global";

/// `ApplicationDescription`: the commands of an application (or of one namespace), grouped by namespace.
pub struct ApplicationDescription<'a> {
    /// by namespace (global first), then by name; real names only
    pub commands: Vec<&'a ConsoleCommand>,
    /// (id, command names and aliases)
    pub namespaces: Vec<(String, Vec<String>)>,
    aliases: Vec<(String, &'a ConsoleCommand)>,
}

/// Application::all($namespace): the keys are names and the aliases of the loaded commands. The
/// commands of the loaders get their aliases registered once Application::all() has loaded them
/// (`loaded`): not yet during the first all() of a run.
pub fn all<'a>(app: &DescribedApplication<'a>, namespace: Option<&str>, loaded: bool) -> Vec<(String, &'a ConsoleCommand)> {
    let mut keys: Vec<(String, &'a ConsoleCommand)> = vec![];
    for c in app.commands {
        keys.push((c.name.clone(), c));
        if !c.lazy || loaded {
            for a in &c.aliases {
                keys.push((a.clone(), c));
            }
        }
    }
    match namespace {
        None => keys,
        Some(ns) => {
            let depth = ns.matches(':').count() + 1;
            keys.into_iter().filter(|(k, _)| extract_namespace(k, Some(depth)) == ns).collect()
        }
    }
}

impl<'a> ApplicationDescription<'a> {
    /// `namespace` is the one findNamespace() resolved (which loads every command)
    pub fn new(app: &DescribedApplication<'a>, namespace: Option<&str>, show_hidden: bool) -> Self {
        let keys = all(app, namespace, namespace.is_some());
        let mut commands = vec![];
        let mut aliases = vec![];
        let mut namespaces = vec![];
        for (ns, set) in Self::sort_commands(keys) {
            let mut names = vec![];
            for (name, command) in set {
                if command.name.is_empty() || (!show_hidden && command.hidden) {
                    continue;
                }
                if command.name == name {
                    commands.push(command);
                } else {
                    aliases.push((name.clone(), command));
                }
                names.push(name);
            }
            namespaces.push((ns, names));
        }
        ApplicationDescription { commands, namespaces, aliases }
    }

    /// `getCommand($name)`: a described command by name or alias.
    pub fn get_command(&self, name: &str) -> Option<&'a ConsoleCommand> {
        self.commands
            .iter()
            .find(|c| c.name == name)
            .copied()
            .or_else(|| self.aliases.iter().find(|(n, _)| n == name).map(|(_, c)| *c))
    }

    /// sortCommands(): the global namespace first, the others by name, each ksort()ed
    fn sort_commands(keys: Vec<(String, &'a ConsoleCommand)>) -> Vec<(String, Vec<(String, &'a ConsoleCommand)>)> {
        let mut global: Vec<(String, &ConsoleCommand)> = vec![];
        let mut spaced: Vec<(String, Vec<(String, &ConsoleCommand)>)> = vec![];
        for (name, command) in keys {
            let key = extract_namespace(&name, Some(1));
            if key.is_empty() || key == GLOBAL_NAMESPACE {
                global.push((name, command));
            } else {
                match spaced.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, v)) => v.push((name, command)),
                    None => spaced.push((key, vec![(name, command)])),
                }
            }
        }
        let mut out = vec![];
        if !global.is_empty() {
            global.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            out.push((GLOBAL_NAMESPACE.to_string(), global));
        }
        spaced.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        for (k, mut set) in spaced {
            set.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            out.push((k, set));
        }
        out
    }
}
