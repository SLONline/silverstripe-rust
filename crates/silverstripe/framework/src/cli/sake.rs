//! SilverStripe\Cli\Sake – `vendor/bin/sake <command>` (here `ss-rust sake <command>`), a Symfony
//! console Application: its default commands (help, list, completion), `flush`, `tasks`,
//! `navigate`, the DevelopmentAdmin commands (DevCommandLoader) and the build tasks (DevTaskLoader).

use super::command::poly_command_cli_wrapper::PolyCommandCliWrapper;
use super::command::tasks_command::TasksCommand;
use super::command_loader::{
    array_command_loader::ArrayCommandLoader, dev_command_loader::DevCommandLoader, dev_task_loader::DevTaskLoader,
    injector_command_loader::InjectorCommandLoader, CommandLoaderInterface, LoadedCommand,
};
use super::console::{
    application_options, describe_application, escape, describe_application_header, describe_application_raw, describe_command,
    find, find_namespace, first_argument, has_parameter_option, render_throwable, ConsoleCommand, ConsoleOutput, Input, InputArgument,
    InputOption, OptionMode,
};
use super::descriptor::descriptor::DescribedApplication;
use super::descriptor::json_descriptor::JsonDescriptor;
use super::descriptor::markdown_descriptor::MarkdownDescriptor;
use super::descriptor::re_structured_text_descriptor::ReStructuredTextDescriptor;
use super::descriptor::xml_descriptor::XmlDescriptor;
use crate::dev::command::dev_command::FAILURE;
use crate::manifest::version_provider::VersionProvider;
use crate::orm::db::DB;
use crate::orm::{DataStore, DbConfig};
use crate::poly_execution::poly_output::{Format, PolyOutput, Verbosity};

/// DescriptorHelper's formats
const DESCRIPTOR_FORMATS: [&str; 5] = ["txt", "xml", "json", "md", "rst"];

/// Sake.max_tasks_to_display
pub const MAX_TASKS_TO_DISPLAY: usize = 20;

/// What running a console command does
pub enum Kind {
    /// A wrapped `PolyCommand` (dev commands and build tasks).
    Poly(PolyCommandCliWrapper),
    /// The `list` command.
    List,
    /// The `help` command.
    Help,
    /// The `tasks` command (`TasksCommand`).
    Tasks,
    /// The `flush` command.
    Flush,
    /// NavigateCommand
    Navigate,
    /// a command this port does not have (completion)
    Unported,
}

/// A command registered in the application, with what running it does.
pub struct Entry {
    /// The command as the console sees it.
    pub cmd: ConsoleCommand,
    /// What running it does.
    pub kind: Kind,
}

/// `SilverStripe\Cli\Sake`: the console application.
pub struct Sake;

/// NavigateCommand::configure() help
const NAVIGATE_HELP: &str = "Use verbose mode to see the HTTP response status code.
The <info>get-vars</> arg can either be separated GET variables, or a full query string
  e.g: <comment>sake navigate about-us/team q=test arrayval[]=value1 arrayval[]=value2</>
  e.g: <comment>sake navigate about-us/team q=test<info>&</info>arrayval[]=value1<info>&</info>arrayval[]=value2</>";

/// DumpCompletionCommand::configure() help ($_SERVER['PHP_SELF'] = the sake script, the shell from $SHELL)
fn completion_help() -> String {
    let full = super::console::sake_script();
    let command_name = std::path::Path::new(&full).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // @realpath($fullCommand) ?: $fullCommand (PHP runs from the project root)
    let base = std::env::var("SS_BASE_PATH").unwrap_or_else(|_| ".".into());
    let real = std::path::Path::new(&base).join(&full).canonicalize().ok().map(|p| p.to_string_lossy().into_owned()).unwrap_or(full.clone());
    // DumpCompletionCommand::guessShell()
    let shell = std::env::var("SHELL").ok().and_then(|s| std::path::Path::new(&s).file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
    let (rc_file, completion_file) = match shell.as_str() {
        "fish" => ("~/.config/fish/config.fish".to_string(), format!("/etc/fish/completions/{command_name}.fish")),
        "zsh" => ("~/.zshrc".to_string(), format!("$fpath[1]/_{command_name}")),
        _ => ("~/.bashrc".to_string(), format!("/etc/bash_completion.d/{command_name}")),
    };
    format!(
        "The <info>%command.name%</> command dumps the shell completion script required
to use shell autocompletion (currently, bash, fish, zsh completion are supported).

<comment>Static installation
-------------------</>

Dump the script to a global completion file and restart your shell:

    <info>%command.full_name% {shell} | sudo tee {completion_file}</>

Or dump the script to a local file and source it:

    <info>%command.full_name% {shell} > completion.sh</>

    <comment># source the file whenever you use the project</>
    <info>source completion.sh</>

    <comment># or add this line at the end of your \"{rc_file}\" file:</>
    <info>source /path/to/completion.sh</>

<comment>Dynamic installation
--------------------</>

Add this to the end of your shell configuration file (e.g. <info>\"{rc_file}\"</>):

    <info>eval \"$({real} completion {shell})\"</>"
    )
}

/// ListCommand's definition (TasksCommand uses it too)
pub fn list_definition() -> (Vec<InputOption>, Vec<InputArgument>) {
    (
        vec![
            InputOption::new("raw", None, OptionMode::None, "To output raw command list"),
            InputOption::new("format", None, OptionMode::Required, "The output format (txt, xml, json, or md)").with_default("txt"),
            InputOption::new("short", None, OptionMode::None, "To skip describing commands' arguments"),
        ],
        vec![InputArgument { is_array: false, name: "namespace", required: false, description: "The namespace name", default: None }],
    )
}

const LIST_HELP: &str = "The <info>%command.name%</info> command lists all commands:

  <info>%command.full_name%</info>

You can also display the commands for a specific namespace:

  <info>%command.full_name% test</info>

You can also output the information in other formats by using the <info>--format</info> option:

  <info>%command.full_name% --format=xml</info>

It's also possible to get raw list of commands (useful for embedding command runner):

  <info>%command.full_name% --raw</info>";

const HELP_HELP: &str = "The <info>%command.name%</info> command displays help for a given command:

  <info>%command.full_name% list</info>

You can also output the help in other formats by using the <info>--format</info> option:

  <info>%command.full_name% --format=xml list</info>

To display the list of available commands, please use the <info>list</info> command.";

impl Sake {
    /// DB::is_active() before the build: connect without a database and create it when it is
    /// missing (DbBuild::doBuild() "Creating database"). Returns the created database's name.
    pub fn ensure_database(cfg: &DbConfig) -> Option<String> {
        use mysql::prelude::Queryable;
        let opts = mysql::OptsBuilder::new()
            .ip_or_hostname(Some(cfg.host.clone()))
            .tcp_port(cfg.port)
            .user(Some(cfg.user.clone()))
            .pass(Some(cfg.pass.clone()))
            .prefer_socket(false)
            .init(vec!["SET NAMES utf8mb4", "SET sql_mode = 'ANSI'"]);
        let mut conn = mysql::Conn::new(opts).ok()?;
        let q = format!("'{}'", crate::orm::connect::my_sql_schema_manager::escape(&cfg.name));
        let exists: Vec<mysql::Row> = conn.query(format!("SHOW DATABASES LIKE {q}")).ok()?;
        if !exists.is_empty() || cfg.name.is_empty() {
            return None;
        }
        // MySQLSchemaManager::createDatabase()
        conn.query_drop(format!(
            "CREATE DATABASE \"{}\" DEFAULT CHARACTER SET utf8mb4 DEFAULT COLLATE utf8mb4_unicode_ci",
            cfg.name
        ))
        .ok()?;
        Some(cfg.name.clone())
    }

    /// gethostname()
    pub fn gethostname() -> Option<String> {
        let out = std::process::Command::new("hostname").output().ok()?;
        let h = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!h.is_empty()).then_some(h)
    }

    /// Application::getLongVersion(): "Silverstripe Sake <info>CMS Recipe: 6.3.0</info>"
    /// the Application as the format descriptors see it
    fn described_application<'a>(ds: &DataStore, commands: &'a [ConsoleCommand]) -> DescribedApplication<'a> {
        DescribedApplication {
            name: "Silverstripe Sake".into(),
            version: VersionProvider { base_path: &ds.base_path }.get_version(),
            commands,
        }
    }

    /// `Sake::getLongVersion()`: `Silverstripe Sake <info>{version}</info>`.
    pub fn get_long_version(ds: &DataStore) -> String {
        let version = VersionProvider { base_path: &ds.base_path }.get_version();
        format!("Silverstripe Sake <info>{version}</info>")
    }

    /// Application::all(): the default commands, Sake's commands, then the command loaders'
    pub fn commands(created_database: Option<String>) -> Vec<Entry> {
        let (list_options, list_arguments) = list_definition();
        let command = |name: &str, description: &str| ConsoleCommand {
            name: name.into(),
            aliases: vec![],
            description: description.into(),
            help: String::new(),
            hidden: false,
            options: vec![],
            arguments: vec![],
            lazy: false,
        };
        // Application::getDefaultCommands() (help, list, completion, _complete) + Sake's flush and tasks
        let mut out = vec![
            Entry {
                cmd: ConsoleCommand {
                    help: HELP_HELP.into(),
                    hidden: true,
                    options: vec![
                        InputOption::new("format", None, OptionMode::Required, "The output format (txt, xml, json, or md)").with_default("txt"),
                        InputOption::new("raw", None, OptionMode::None, "To output raw command help"),
                    ],
                    arguments: vec![InputArgument { is_array: false, name: "command_name", required: false, description: "The command name", default: Some("help") }],
                    ..command("help", "Display help for a command")
                },
                kind: Kind::Help,
            },
            Entry {
                cmd: ConsoleCommand {
                    // Sake adds the deprecated alias "sake dev"
                    aliases: vec!["dev".into()],
                    help: LIST_HELP.into(),
                    hidden: true,
                    options: list_options.clone(),
                    arguments: list_arguments.clone(),
                    ..command("list", "List commands")
                },
                kind: Kind::List,
            },
            Entry {
                cmd: ConsoleCommand {
                    help: completion_help(),
                    options: vec![InputOption::new("debug", None, OptionMode::None, "Tail the completion debug log")],
                    arguments: vec![InputArgument {
                        is_array: false,
                        name: "shell",
                        required: false,
                        description: "The shell type (e.g. \"bash\"), the value of the \"$SHELL\" env var will be used if this is not given",
                        default: None,
                    }],
                    ..command("completion", "Dump the shell completion script")
                },
                kind: Kind::Unported,
            },
            Entry {
                cmd: ConsoleCommand {
                    hidden: true,
                    options: vec![
                        InputOption::new("shell", Some("s"), OptionMode::Required, "The shell type (\"bash\", \"fish\", \"zsh\")"),
                        InputOption::new("input", Some("i"), OptionMode::Required, "An array of input tokens (e.g. COMP_WORDS or argv)").with_array(),
                        InputOption::new("current", Some("c"), OptionMode::Required, "The index of the \"input\" array that the cursor is in (e.g. COMP_CWORD)"),
                        InputOption::new("api-version", Some("a"), OptionMode::Required, "The API version of the completion script"),
                        InputOption::new("symfony", Some("S"), OptionMode::Required, "deprecated"),
                    ],
                    ..command("_complete", "Internal command to provide shell completion suggestions")
                },
                kind: Kind::Unported,
            },
            Entry { cmd: command("flush", "Flush the cache (or use the <info>--flush</info> flag with any command)"), kind: Kind::Flush },
        ];
        let tasks = DevTaskLoader::get_commands();
        out.push(Entry { cmd: TasksCommand::console_command(tasks.len() > MAX_TASKS_TO_DISPLAY), kind: Kind::Tasks });
        // addCommandLoadersFromConfig(): Sake.command_loaders (dev-commands, dev-tasks, injected)
        // as one ArrayCommandLoader
        let loader = ArrayCommandLoader::new(vec![
            Box::new(DevCommandLoader::loader(created_database)),
            Box::new(DevTaskLoader::loader()),
            Box::new(InjectorCommandLoader::new()),
        ]);
        for name in loader.get_names() {
            match loader.get(&name) {
                Ok(LoadedCommand::Poly(wrapper)) => out.push(Entry { cmd: wrapper.console_command(), kind: Kind::Poly(wrapper) }),
                Ok(LoadedCommand::Navigate) => out.push(Entry {
            cmd: ConsoleCommand {
                help: NAVIGATE_HELP.into(),
                arguments: vec![
                    InputArgument {
                        is_array: false,
                        name: "path",
                        required: true,
                        description: "Relative path to navigate to (e.g: <info>about-us/team</>). Can optionally start with a \"/\"",
                        default: None,
                    },
                    InputArgument { is_array: true, name: "get-vars", required: false, description: "Optional GET variables or a query string", default: None },
                ],
                lazy: true,
                ..command("navigate", "Navigate to a URL on your site via a simulated HTTP request")
            },
            kind: Kind::Navigate,
        }),
                Err(_) => {}
            }
        }
        out
    }

    /// Application::run() / doRun(); returns the exit code
    pub fn run(ds: &DataStore, args: &[String], created_database: Option<String>) -> i32 {
        DB::set_cli(true);
        crate::dev::tasks::register();
        crate::session_manager::register_tasks();
        let tokens: Vec<String> = args.to_vec();
        let has = |v: &[&str]| has_parameter_option(&tokens, v);
        // Application::configureIO()
        let tty = |fd_is_tty: bool| {
            if has(&["--ansi"]) {
                true
            } else if has(&["--no-ansi"]) {
                false
            } else if std::env::var("NO_COLOR").map(|v| !v.is_empty()).unwrap_or(false) {
                false
            } else {
                fd_is_tty
            }
        };
        let decorated = tty(std::io::IsTerminal::is_terminal(&std::io::stdout()));
        let err_decorated = tty(std::io::IsTerminal::is_terminal(&std::io::stderr()));
        let verbosity = if has(&["--silent"]) {
            Verbosity::Silent
        } else if has(&["--quiet", "-q"]) {
            Verbosity::Quiet
        } else if has(&["-vvv", "--verbose=3"]) {
            Verbosity::Debug
        } else if has(&["-vv", "--verbose=2"]) {
            Verbosity::VeryVerbose
        } else if has(&["-v", "--verbose=1", "--verbose"]) {
            Verbosity::Verbose
        } else {
            Verbosity::Normal
        };
        let interactive = !has(&["--no-interaction", "-n"]);
        let out = ConsoleOutput::new(false, verbosity, decorated);
        let err = ConsoleOutput::new(true, verbosity, err_decorated);
        if verbosity == Verbosity::Quiet || verbosity == Verbosity::Silent {
            DB::quiet(true);
        }

        if has(&["--version", "-V"]) {
            out.writeln(&Self::get_long_version(ds));
            return 0;
        }
        let entries = Self::commands(created_database);
        let all: Vec<ConsoleCommand> = entries.iter().map(|e| clone_command(&e.cmd)).collect();
        let app_options = application_options();
        let mut name = first_argument(&tokens, &app_options);
        let mut want_help = false;
        let mut help_of_list = false;
        if has(&["--help", "-h"]) {
            if name.is_none() {
                name = Some("help".into());
                help_of_list = true;
            } else {
                want_help = true;
            }
        }
        let name = name.unwrap_or_else(|| "list".into());

        let idx = match find(&all, &name, want_help) {
            Ok(i) => i,
            Err(e) => {
                if !e.namespace_not_found && e.alternatives.len() == 1 && interactive {
                    // "Do you want to run … instead?"
                    let alternative = e.alternatives[0].clone();
                    out.writeln("");
                    let line = format!("Command \"{name}\" is not defined.");
                    let len = line.chars().count() + 4;
                    out.writeln(&format!(
                        "<error>{}</error>\n<error>  {}  </error>\n<error>{}</error>",
                        " ".repeat(len),
                        super::console::escape(&line),
                        " ".repeat(len)
                    ));
                    out.writeln("");
                    out.writeln(&format!(" <info>Do you want to run \"{alternative}\" instead? </info> (yes/no) [<comment>no</comment>]:"));
                    out.write(" > ");
                    let mut answer = String::new();
                    let _ = std::io::stdin().read_line(&mut answer);
                    if !answer.trim().to_lowercase().starts_with('y') {
                        return 1;
                    }
                    match find(&all, &alternative, false) {
                        Ok(i) => i,
                        Err(_) => return 1,
                    }
                } else {
                    if !e.namespace_not_found {
                        if let Ok(ns) = find_namespace(&all, &name) {
                            describe_application_header(&err, &Self::get_long_version(ds));
                            describe_application(&err, &all, Some(&ns), Some(&ns));
                            return 1;
                        }
                    }
                    err.write_at("", true, true);
                    render_throwable(&err, &e.message, "Symfony\\Component\\Console\\Exception\\CommandNotFoundException", verbosity >= Verbosity::Verbose);
                    return 1;
                }
            }
        };

        // --help: get() answers with the help command for the found command
        if want_help || help_of_list {
            let target = if help_of_list { all.iter().position(|c| c.name == "list").unwrap() } else { idx };
            describe_command(&out, &all[target]);
            return 0;
        }

        let entry = &entries[idx];
        let mut options = entry.cmd.options.clone();
        options.extend(app_options);
        let input = match Input::bind(&tokens, &options, &entry.cmd.arguments) {
            Ok(i) => i,
            Err(message) => {
                err.write_at("", true, true);
                render_throwable(&err, &message, "Symfony\\Component\\Console\\Exception\\RuntimeException", verbosity >= Verbosity::Verbose);
                err.write_at(&format!("<info>{}</info>", entry.cmd.long_synopsis()), true, true);
                err.write_at("", true, true);
                return 1;
            }
        };

        match &entry.kind {
            Kind::Poly(wrapper) => {
                let mut output = PolyOutput::new(Format::Ansi, verbosity, decorated);
                wrapper.execute(ds, &input, &mut output)
            }
            Kind::Flush => {
                // the flush itself happens when the kernel boots
                out.writeln("Cache flushed.");
                0
            }
            Kind::List => Self::list(ds, &out, &err, &all, &entry.cmd, &input, input.argument(0).map(|s| s.to_string()), false, verbosity),
            Kind::Tasks => Self::list(ds, &out, &err, &all, &entry.cmd, &input, Some("tasks".into()), true, verbosity),
            Kind::Help => {
                let target = input.argument(0).unwrap_or("help").to_string();
                match find(&all, &target, false) {
                    Ok(i) => {
                        let format = input.get_option_value("format").unwrap_or_else(|| "txt".into());
                        match format.as_str() {
                            "txt" => describe_command(&out, &all[i]),
                            "xml" => XmlDescriptor::describe_command(&out, &all[i], false),
                            "json" => JsonDescriptor::describe_command(&out, &all[i], false),
                            "md" => MarkdownDescriptor::describe_command(&out, &all[i], false),
                            "rst" => ReStructuredTextDescriptor::describe_command(&out, &all[i], false),
                            _ => {
                                err.write_at("", true, true);
                                render_throwable(&err, &format!("Unsupported format \"{format}\"."), "Symfony\\Component\\Console\\Exception\\InvalidArgumentException", false);
                                err.write_at(&format!("<info>{}</info>", escape(&entry.cmd.long_synopsis())), true, true);
                                err.write_at("", true, true);
                                return 1;
                            }
                        }
                        0
                    }
                    Err(e) => {
                        err.write_at("", true, true);
                        render_throwable(&err, &e.message, "Symfony\\Component\\Console\\Exception\\CommandNotFoundException", verbosity >= Verbosity::Verbose);
                        err.write_at(&format!("<info>{}</info>", entry.cmd.long_synopsis()), true, true);
                        err.write_at("", true, true);
                        1
                    }
                }
            }
            Kind::Navigate => {
                let path = input.argument(0).unwrap_or("").to_string();
                let get_vars: Vec<String> = input.arguments.iter().skip(1).cloned().collect();
                let host = ds.host.clone().unwrap_or_default();
                crate::cli::command::navigate_command::NavigateCommand::execute(&path, &get_vars, None, &host, &out)
            }
            Kind::Unported => {
                err.write_at("", true, true);
                render_throwable(&err, &format!("The \"{}\" command is not available in ss-rust.", entry.cmd.name), "LogicException", false);
                FAILURE
            }
        }
    }

    /// ListCommand::execute() (and TasksCommand, which ignores the task limit)
    #[allow(clippy::too_many_arguments)]
    fn list(
        ds: &DataStore,
        out: &ConsoleOutput,
        err: &ConsoleOutput,
        all: &[ConsoleCommand],
        command: &ConsoleCommand,
        input: &Input,
        namespace: Option<String>,
        ignore_task_limit: bool,
        verbosity: Verbosity,
    ) -> i32 {
        // DescriptorHelper::describe(): an unknown format fails first
        let format = input.get_option_value("format").unwrap_or_else(|| "txt".into());
        if !DESCRIPTOR_FORMATS.contains(&format.as_str()) {
            err.write_at("", true, true);
            render_throwable(err, &format!("Unsupported format \"{format}\"."), "Symfony\\Component\\Console\\Exception\\InvalidArgumentException", false);
            err.write_at(&format!("<info>{}</info>", escape(&command.long_synopsis())), true, true);
            err.write_at("", true, true);
            return 1;
        }
        // Sake::all(): too many tasks are left out of the main list
        let tasks = all.iter().filter(|c| c.name.starts_with("tasks:")).count();
        let mut shown: Vec<ConsoleCommand> = all.iter().map(clone_command).collect();
        if !ignore_task_limit && namespace.is_none() && tasks > MAX_TASKS_TO_DISPLAY {
            shown.retain(|c| !c.name.starts_with("tasks:"));
        }
        let raw = input.get_option("raw");
        if !raw && format == "txt" {
            describe_application_header(out, &Self::get_long_version(ds));
        }
        let resolved = match &namespace {
            Some(ns) => match find_namespace(&shown, ns) {
                Ok(r) => Some(r),
                Err(e) => {
                    err.write_at("", true, true);
                    render_throwable(err, &e.message, "Symfony\\Component\\Console\\Exception\\NamespaceNotFoundException", verbosity >= Verbosity::Verbose);
                    err.write_at(&format!("<info>{}</info>", command.long_synopsis()), true, true);
                    err.write_at("", true, true);
                    return 1;
                }
            },
            None => None,
        };
        if format != "txt" {
            let app = Self::described_application(ds, &shown);
            let short = input.get_option("short");
            let given = namespace.as_deref();
            let ns = resolved.as_deref();
            match format.as_str() {
                "xml" => XmlDescriptor::describe_application(out, &app, given, ns, short),
                "json" => JsonDescriptor::describe_application(out, &app, given, ns, short),
                "md" => MarkdownDescriptor::describe_application(out, &app, ns, short),
                _ => ReStructuredTextDescriptor::describe_application(out, &app, ns, short),
            }
            return 0;
        }
        if raw {
            describe_application_raw(out, &shown, resolved.as_deref());
        } else {
            describe_application(out, &shown, namespace.as_deref(), resolved.as_deref());
        }
        0
    }
}

fn clone_command(c: &ConsoleCommand) -> ConsoleCommand {
    ConsoleCommand {
        name: c.name.clone(),
        aliases: c.aliases.clone(),
        description: c.description.clone(),
        help: c.help.clone(),
        hidden: c.hidden,
        options: c.options.clone(),
        lazy: c.lazy,
        arguments: c.arguments.clone(),
    }
}
