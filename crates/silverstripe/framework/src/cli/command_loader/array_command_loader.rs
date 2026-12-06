//! `SilverStripe\Cli\CommandLoader\ArrayCommandLoader` – several command loaders as one (Sake's
//! `command_loaders`): the first loader that has a command gives it.

use super::{CommandLoaderInterface, LoadedCommand};

/// `ArrayCommandLoader`: combines several command loaders; the first that has a command wins.
pub struct ArrayCommandLoader {
    /// private array $loaders
    loaders: Vec<Box<dyn CommandLoaderInterface>>,
}

impl ArrayCommandLoader {
    /// __construct(array $loaders)
    pub fn new(loaders: Vec<Box<dyn CommandLoaderInterface>>) -> ArrayCommandLoader {
        ArrayCommandLoader { loaders }
    }
}

impl CommandLoaderInterface for ArrayCommandLoader {
    fn get(&self, name: &str) -> Result<LoadedCommand, String> {
        for loader in &self.loaders {
            if loader.has(name) {
                return loader.get(name);
            }
        }
        Err(format!("Command \"{name}\" does not exist."))
    }

    fn has(&self, name: &str) -> bool {
        self.loaders.iter().any(|l| l.has(name))
    }

    /// getNames(): array_unique() of every loader's names
    fn get_names(&self) -> Vec<String> {
        let mut names: Vec<String> = vec![];
        for loader in &self.loaders {
            for n in loader.get_names() {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        names
    }
}
