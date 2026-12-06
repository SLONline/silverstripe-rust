//! Symfony\Component\Console\Descriptor\ReStructuredTextDescriptor – `--format=rst` (written
//! formatted, not decorated)

use super::application_description::{all, ApplicationDescription, GLOBAL_NAMESPACE};
use super::descriptor::{DescribedApplication, Descriptor};
use crate::cli::console::{ConsoleCommand, ConsoleOutput, InputArgument, InputOption, OptionMode};

const PART_CHAR: &str = "=";
const CHAPTER_CHAR: &str = "-";
const SECTION_CHAR: &str = "~";
const SUBSECTION_CHAR: &str = ".";
const SUBSUBSECTION_CHAR: &str = "^";
const PARAGRAPHS_CHAR: &str = "\"";

/// Symfony `ReStructuredTextDescriptor`: `--format=rst`.
pub struct ReStructuredTextDescriptor;

impl ReStructuredTextDescriptor {
    fn write(out: &ConsoleOutput, content: &str) {
        out.write_undecorated(content);
    }

    fn yes(b: bool) -> &'static str {
        if b {
            "yes"
        } else {
            "no"
        }
    }

    fn describe_input_argument(out: &ConsoleOutput, a: &InputArgument) {
        // `$argument->getName() ?: '<none>'."\n"...`: PHP's precedence leaves only the name
        if !a.name.is_empty() {
            Self::write(out, a.name);
            return;
        }
        let description = if a.description.is_empty() {
            String::new()
        } else {
            format!("{}\n\n", regex::Regex::new(r"\s*[\r\n]\s*").unwrap().replace_all(a.description, "\n"))
        };
        Self::write(
            out,
            &format!(
                "<none>\n{}\n\n{description}- **Is required**: {}\n- **Is array**: {}\n- **Default**: ``{}``",
                "",
                Self::yes(a.required),
                Self::yes(a.is_array),
                Descriptor::var_export(&Descriptor::argument_default(a)).replace('\n', "")
            ),
        );
    }

    fn describe_input_option(out: &ConsoleOutput, o: &InputOption) {
        let mut name = format!("\\-\\-{}", o.name);
        if o.mode == OptionMode::Negatable {
            name.push_str(&format!("|\\-\\-no-{}", o.name));
        }
        if let Some(s) = o.shortcut {
            name.push_str(&format!("|-{}", s.replace('|', "|-")));
        }
        let description = if o.description.is_empty() {
            String::new()
        } else {
            format!("{}\n\n", regex::Regex::new(r"\s*[\r\n]\s*").unwrap().replace_all(&o.description, "\n\n"))
        };
        Self::write(
            out,
            &format!(
                "{name}\n{}\n\n{description}- **Accept value**: {}\n- **Is value required**: {}\n- **Is multiple**: {}\n- **Is negatable**: {}\n- **Default**: ``{}``\n",
                PARAGRAPHS_CHAR.repeat(Descriptor::width(&name)),
                Self::yes(o.accept_value()),
                Self::yes(o.is_value_required()),
                Self::yes(o.is_array),
                Self::yes(o.mode == OptionMode::Negatable),
                Descriptor::var_export(&Descriptor::option_default(o)).replace('\n', "")
            ),
        );
    }

    /// getNonDefaultOptions(): without the global options
    fn non_default_options(options: &[InputOption]) -> Vec<&InputOption> {
        const GLOBAL: [&str; 7] = ["help", "silent", "quiet", "verbose", "version", "ansi", "no-interaction"];
        options.iter().filter(|o| !GLOBAL.contains(&o.name)).collect()
    }

    fn describe_input_definition(out: &ConsoleOutput, options: &[InputOption], arguments: &[InputArgument]) {
        let show_arguments = !arguments.is_empty();
        if show_arguments {
            Self::write(out, &format!("Arguments\n{}", SUBSUBSECTION_CHAR.repeat(9)));
            for a in arguments {
                Self::write(out, "\n\n");
                Self::describe_input_argument(out, a);
            }
        }
        let non_default = Self::non_default_options(options);
        if !non_default.is_empty() {
            if show_arguments {
                Self::write(out, "\n\n");
            }
            Self::write(out, &format!("Options\n{}\n\n", SUBSUBSECTION_CHAR.repeat(7)));
            for o in non_default {
                Self::describe_input_option(out, o);
                Self::write(out, "\n");
            }
        }
    }

    /// `describeCommand()`: writes the command as reStructuredText.
    pub fn describe_command(out: &ConsoleOutput, c: &ConsoleCommand, short: bool) {
        let description = if c.description.is_empty() { String::new() } else { format!("{}\n\n", c.description) };
        if short {
            let usages: String = c.aliases.iter().map(|u| format!("- ``{u}``\n")).collect();
            Self::write(
                out,
                &format!(
                    "``{}``\n{}\n\n{description}Usage\n{}\n\n{usages}",
                    c.name,
                    SUBSECTION_CHAR.repeat(Descriptor::width(&c.name)),
                    PARAGRAPHS_CHAR.repeat(5)
                ),
            );
            return;
        }
        for alias in &c.aliases {
            Self::write(out, &format!(".. _{alias}:\n\n"));
        }
        let usages: String =
            std::iter::once(c.long_synopsis()).chain(c.aliases.iter().cloned()).chain(Descriptor::usages(c)).map(|u| format!("- ``{u}``\n")).collect();
        Self::write(
            out,
            &format!(
                "{}\n{}\n\n{description}Usage\n{}\n\n{usages}",
                c.name,
                SUBSECTION_CHAR.repeat(Descriptor::width(&c.name)),
                SUBSUBSECTION_CHAR.repeat(5)
            ),
        );
        let help = c.processed_help();
        if !help.is_empty() {
            Self::write(out, "\n");
            Self::write(out, &help);
        }
        let options = Descriptor::merged_options(c);
        if !options.is_empty() || !c.arguments.is_empty() {
            Self::write(out, "\n\n");
            Self::describe_input_definition(out, &options, &c.arguments);
        }
    }

    /// removeAliasesAndHiddenCommands(), and never `completion`
    fn remove_aliases_and_hidden<'a>(commands: Vec<(String, &'a ConsoleCommand)>) -> Vec<(String, &'a ConsoleCommand)> {
        let mut seen: Vec<String> = vec![];
        let mut out = vec![];
        for (key, c) in commands {
            if c.hidden || c.aliases.contains(&key) || key == "completion" || seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            out.push((key, c));
        }
        out
    }

    /// Application::all() for a namespace of the table of contents (every command is loaded by then)
    fn namespace_commands<'a>(app: &DescribedApplication<'a>, namespace: &str) -> Vec<(String, &'a ConsoleCommand)> {
        let ns = if namespace == GLOBAL_NAMESPACE { "" } else { namespace };
        Self::remove_aliases_and_hidden(all(app, Some(ns), true))
    }

    /// `describeApplication()`: writes the application (or one namespace) as reStructuredText.
    pub fn describe_application(out: &ConsoleOutput, app: &DescribedApplication, namespace: Option<&str>, short: bool) {
        let description = ApplicationDescription::new(app, namespace, false);
        let title = Descriptor::application_title(app);
        Self::write(out, &format!("{title}\n{}", PART_CHAR.repeat(Descriptor::width(&title))));
        // setVisibleNamespaces(): namespaces with a visible command that is not an alias
        let visible: Vec<&String> = description
            .namespaces
            .iter()
            .filter(|(_, names)| names.iter().any(|n| description.commands.iter().any(|c| &c.name == n && !c.hidden)))
            .map(|(id, _)| id)
            .collect();
        // createTableOfContents()
        let chapter = "Table of Contents";
        Self::write(out, &format!("\n\n{chapter}\n{}\n\n", CHAPTER_CHAR.repeat(Descriptor::width(chapter))));
        for ns in &visible {
            if ns.as_str() != GLOBAL_NAMESPACE {
                Self::write(out, "\n\n");
                Self::write(out, &format!("{ns}\n{}\n\n", SECTION_CHAR.repeat(Descriptor::width(ns))));
            }
            let commands = Self::namespace_commands(app, ns);
            Self::write(out, "\n\n");
            Self::write(out, &commands.iter().map(|(k, _)| format!("- `{k}`_")).collect::<Vec<_>>().join("\n"));
        }
        // describeCommands()
        let commands_title = "Commands";
        Self::write(out, &format!("\n\n{commands_title}\n{}\n\n", CHAPTER_CHAR.repeat(Descriptor::width(commands_title))));
        for ns in &visible {
            if ns.as_str() == GLOBAL_NAMESPACE {
                Self::write(out, &format!("Global\n{}\n\n", SECTION_CHAR.repeat(6)));
            } else {
                Self::write(out, &format!("{ns}\n{}\n\n", SECTION_CHAR.repeat(Descriptor::width(ns))));
            }
            for (_, c) in Self::namespace_commands(app, ns) {
                Self::describe_command(out, c, short);
                Self::write(out, "\n\n");
            }
        }
    }
}
