//! SilverStripe\Cli\Command\TasksCommand – `sake tasks`: the list command for the `tasks` namespace
//! (Sake::execute() runs it through ListCommand, ignoring the task limit)

use crate::cli::console::ConsoleCommand;
use crate::cli::sake::list_definition;

/// `TasksCommand`: the `sake tasks` command (list of build tasks).
pub struct TasksCommand;

impl TasksCommand {
    /// #[AsCommand(name: 'tasks', aliases: ['dev/tasks'])] with the list command's definition;
    /// hidden unless Sake hides the tasks from the main list
    pub fn console_command(should_hide_tasks: bool) -> ConsoleCommand {
        let (options, arguments) = list_definition();
        ConsoleCommand {
            name: "tasks".into(),
            aliases: vec!["dev/tasks".into()],
            description: "<fg=blue>See a list of build tasks to run</>".into(),
            help: "If you want to display the tasks in the main commands list, update the <info>SilverStripe\\Cli\\Sake.max_tasks_to_display</info> configuration.\n<comment>\nSilverStripe\\Cli\\Sake:\n  max_tasks_to_display: 50\n</>\nSet the value to 0 to always display tasks in the main command list regardless of how many there are.".into(),
            hidden: !should_hide_tasks,
            options,
            arguments,
            lazy: false,
        }
    }
}
