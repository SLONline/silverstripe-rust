//! SilverStripe\PolyExecution\PolyCommand – a command that runs both in the CLI (sake) and over HTTP

use crate::cli::console::{Input, InputOption};
use crate::orm::DataStore;
use crate::poly_execution::poly_output::PolyOutput;

/// `PolyCommand`: a command that runs in the CLI (sake) and over HTTP.
pub trait PolyCommand {
    /// getName(): `static::$commandName`
    fn get_name(&self) -> String;
    /// getDescription(): `static::$description`
    fn get_description(&self) -> String;
    /// getTitle()
    fn get_title(&self) -> String;
    /// getHelp(): `static::$help`
    fn get_help(&self) -> String {
        String::new()
    }
    /// getOptions()
    fn get_options(&self) -> Vec<InputOption> {
        vec![]
    }
    /// canRunInCli(): `can_run_in_cli` config
    fn can_run_in_cli(&self) -> bool {
        true
    }
    /// canRunInBrowser(): `can_run_in_browser` config
    fn can_run_in_browser(&self) -> bool {
        true
    }
    /// `permissions_for_browser_execution` config: any of them lets a member run the command in the browser
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec![]
    }
    /// PolyCommand::canRunInBrowser(): always in dev mode, else `can_run_in_browser` and any of the
    /// permissions; `check` is Permission::check() for the current member
    fn can_run_in_browser_for(&self, is_dev: bool, check: &dyn Fn(&[&str]) -> bool) -> bool {
        if is_dev {
            return true;
        }
        if !self.can_run_in_browser() {
            return false;
        }
        let permissions = self.permissions_for_browser_execution();
        permissions.is_empty() || check(&permissions)
    }
    /// PolyCommand::getOptionsForTemplate(): Name, Description (HTML) and Default of each option
    fn get_options_for_template(&self) -> Vec<(String, String, Option<String>)> {
        let formatter = crate::poly_execution::html_output_formatter::HtmlOutputFormatter::create();
        self.get_options()
            .iter()
            .map(|o| {
                // a bool default is 1/0, as passed in the query string
                let default = match (&o.mode, &o.default) {
                    (crate::cli::console::OptionMode::Negatable | crate::cli::console::OptionMode::None, Some(d)) => {
                        Some(if !d.is_empty() && d != "0" { "1".to_string() } else { "0".to_string() })
                    }
                    // VALUE_NONE defaults to false
                    (crate::cli::console::OptionMode::None, None) => Some("0".to_string()),
                    (_, d) => d.clone(),
                };
                (o.name.to_string(), formatter.format(&o.description), default)
            })
            .collect()
    }
    /// run(): what the command does, with its own output around execute()
    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32;
}
