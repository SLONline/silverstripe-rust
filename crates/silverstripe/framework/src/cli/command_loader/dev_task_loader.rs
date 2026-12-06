//! SilverStripe\Cli\CommandLoader\DevTaskLoader – the enabled build tasks as `tasks:<name>` with the
//! alias `dev/tasks/<name>`

use super::poly_command_loader::PolyCommandLoader;
use crate::cli::command::poly_command_cli_wrapper::PolyCommandCliWrapper;
use crate::dev::task_runner::TaskRunner;
use crate::poly_execution::poly_command::PolyCommand;

/// `DevTaskLoader`: loads the enabled build tasks as `tasks:<name>` commands.
pub struct DevTaskLoader;

impl DevTaskLoader {
    /// the loader: getCommands() is every enabled task under `dev/tasks/<name>` (canRunInCli() is
    /// checked by PolyCommandLoader)
    pub fn loader() -> PolyCommandLoader {
        PolyCommandLoader::new(Box::new(|| {
            TaskRunner::get_task_list()
                .into_iter()
                .filter(|(_, t)| t.is_enabled())
                .map(|(name, t)| {
                    let alias = format!("dev/{}", name.replacen("tasks:", "tasks/", 1));
                    let t: Box<dyn PolyCommand> = Box::new(TaskCommand(t));
                    (alias, t)
                })
                .collect()
        }))
    }

    /// every command of the loader, in its order
    pub fn get_commands() -> Vec<PolyCommandCliWrapper> {
        use super::CommandLoaderInterface;
        let loader = Self::loader();
        loader.get_names().iter().filter_map(|n| loader.get_wrapper(n).ok()).collect()
    }
}

/// a BuildTask as a PolyCommand trait object
struct TaskCommand(Box<dyn crate::dev::build_task::BuildTask>);

impl PolyCommand for TaskCommand {
    fn get_name(&self) -> String {
        self.0.get_name()
    }
    fn get_description(&self) -> String {
        self.0.get_description()
    }
    fn get_title(&self) -> String {
        self.0.get_title()
    }
    fn get_help(&self) -> String {
        self.0.get_help()
    }
    fn get_options(&self) -> Vec<crate::cli::console::InputOption> {
        self.0.get_options()
    }
    fn can_run_in_cli(&self) -> bool {
        self.0.can_run_in_cli()
    }
    fn can_run_in_browser(&self) -> bool {
        self.0.can_run_in_browser()
    }
    fn run(&self, ds: &crate::orm::DataStore, input: &crate::cli::console::Input, output: &mut crate::poly_execution::poly_output::PolyOutput) -> i32 {
        self.0.run(ds, input, output)
    }
}
