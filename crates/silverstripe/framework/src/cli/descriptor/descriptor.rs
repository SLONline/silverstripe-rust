//! Symfony\Component\Console\Descriptor\Descriptor – what every format descriptor shares: the
//! application being described and the PHP values of option and argument defaults

use crate::cli::console::{application_options, ConsoleCommand, InputArgument, InputOption, OptionMode};

/// The Application a descriptor describes
pub struct DescribedApplication<'a> {
    /// Application::getName()
    pub name: String,
    /// Application::getVersion()
    pub version: String,
    /// every command, hidden ones included
    pub commands: &'a [ConsoleCommand],
}

/// InputOption::getDefault() / InputArgument::getDefault() as a PHP value
#[derive(Clone, Debug, PartialEq)]
pub enum DefaultValue {
    /// PHP `null`.
    Null,
    /// A PHP bool.
    Bool(bool),
    /// A PHP string.
    Str(String),
    /// A PHP list of strings.
    Array(Vec<String>),
}

/// Symfony `Descriptor`: helpers shared by the format descriptors.
pub struct Descriptor;

impl Descriptor {
    /// InputOption::setDefault(): VALUE_NONE options default to false, arrays to [], negatable ones to null
    pub fn option_default(o: &InputOption) -> DefaultValue {
        if o.is_array {
            return DefaultValue::Array(o.default.iter().cloned().collect());
        }
        match (o.mode, &o.default) {
            (OptionMode::None, _) => DefaultValue::Bool(false),
            // a negatable option's default is a bool (`with_default("1")` = true)
            (OptionMode::Negatable, Some(d)) => DefaultValue::Bool(!d.is_empty() && d != "0"),
            (_, Some(d)) => DefaultValue::Str(d.clone()),
            (_, None) => DefaultValue::Null,
        }
    }

    /// InputArgument::setDefault(): an array argument defaults to []
    pub fn argument_default(a: &InputArgument) -> DefaultValue {
        if a.is_array {
            return DefaultValue::Array(a.default.iter().map(|d| d.to_string()).collect());
        }
        match a.default {
            Some(d) => DefaultValue::Str(d.to_string()),
            None => DefaultValue::Null,
        }
    }

    /// var_export($value, true)
    pub fn var_export(v: &DefaultValue) -> String {
        let quote = |s: &str| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"));
        match v {
            DefaultValue::Null => "NULL".into(),
            DefaultValue::Bool(b) => b.to_string(),
            DefaultValue::Str(s) => quote(s),
            DefaultValue::Array(items) => {
                let mut out = String::from("array (\n");
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&format!("  {i} => {},\n", quote(item)));
                }
                out.push(')');
                out
            }
        }
    }

    /// Command::mergeApplicationDefinition(false): the command's options, then the application's
    pub fn merged_options(c: &ConsoleCommand) -> Vec<InputOption> {
        let mut options = c.options.clone();
        for o in application_options() {
            if !options.iter().any(|x| x.name == o.name) {
                options.push(o);
            }
        }
        options
    }

    /// Command::getUsages() – none of Sake's commands adds a usage example
    pub fn usages(_c: &ConsoleCommand) -> Vec<String> {
        vec![]
    }

    /// Helper::width()
    pub fn width(s: &str) -> usize {
        s.chars().count()
    }

    /// MarkdownDescriptor / ReStructuredTextDescriptor getApplicationTitle()
    pub fn application_title(app: &DescribedApplication) -> String {
        if app.name == "UNKNOWN" {
            return "Console Tool".into();
        }
        if app.version != "UNKNOWN" {
            return format!("{} {}", app.name, app.version);
        }
        app.name.clone()
    }
}
