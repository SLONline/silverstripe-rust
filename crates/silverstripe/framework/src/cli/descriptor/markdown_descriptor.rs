//! Symfony\Component\Console\Descriptor\MarkdownDescriptor – `--format=md` (written formatted, not
//! decorated)

use super::application_description::{ApplicationDescription, GLOBAL_NAMESPACE};
use super::descriptor::{DescribedApplication, Descriptor};
use crate::cli::console::{ConsoleCommand, ConsoleOutput, InputArgument, InputOption, OptionMode};

/// Symfony `MarkdownDescriptor`: `--format=md`.
pub struct MarkdownDescriptor;

impl MarkdownDescriptor {
    fn write(out: &ConsoleOutput, content: &str) {
        out.write_undecorated(content);
    }

    fn lines(s: &str) -> String {
        regex::Regex::new(r"\s*[\r\n]\s*").unwrap().replace_all(s, "\n").into_owned()
    }

    fn yes(b: bool) -> &'static str {
        if b {
            "yes"
        } else {
            "no"
        }
    }

    fn describe_input_argument(out: &ConsoleOutput, a: &InputArgument) {
        let name = if a.name.is_empty() { "<none>" } else { a.name };
        let description = if a.description.is_empty() { String::new() } else { format!("{}\n\n", Self::lines(a.description)) };
        Self::write(
            out,
            &format!(
                "#### `{name}`\n\n{description}* Is required: {}\n* Is array: {}\n* Default: `{}`",
                Self::yes(a.required),
                Self::yes(a.is_array),
                Descriptor::var_export(&Descriptor::argument_default(a)).replace('\n', "")
            ),
        );
    }

    fn describe_input_option(out: &ConsoleOutput, o: &InputOption) {
        let mut name = format!("--{}", o.name);
        if o.mode == OptionMode::Negatable {
            name.push_str(&format!("|--no-{}", o.name));
        }
        if let Some(s) = o.shortcut {
            name.push_str(&format!("|-{}", s.replace('|', "|-")));
        }
        let description = if o.description.is_empty() { String::new() } else { format!("{}\n\n", Self::lines(&o.description)) };
        Self::write(
            out,
            &format!(
                "#### `{name}`\n\n{description}* Accept value: {}\n* Is value required: {}\n* Is multiple: {}\n* Is negatable: {}\n* Default: `{}`",
                Self::yes(o.accept_value()),
                Self::yes(o.is_value_required()),
                Self::yes(o.is_array),
                Self::yes(o.mode == OptionMode::Negatable),
                Descriptor::var_export(&Descriptor::option_default(o)).replace('\n', "")
            ),
        );
    }

    fn describe_input_definition(out: &ConsoleOutput, options: &[InputOption], arguments: &[InputArgument]) {
        let show_arguments = !arguments.is_empty();
        if show_arguments {
            Self::write(out, "### Arguments");
            for a in arguments {
                Self::write(out, "\n\n");
                Self::describe_input_argument(out, a);
            }
        }
        if !options.is_empty() {
            if show_arguments {
                Self::write(out, "\n\n");
            }
            Self::write(out, "### Options");
            for o in options {
                Self::write(out, "\n\n");
                Self::describe_input_option(out, o);
            }
        }
    }

    /// `describeCommand()`: writes the command as Markdown.
    pub fn describe_command(out: &ConsoleOutput, c: &ConsoleCommand, short: bool) {
        let heading = format!("`{}`\n{}\n\n", c.name, "-".repeat(Descriptor::width(&c.name) + 2));
        let description = if c.description.is_empty() { String::new() } else { format!("{}\n\n", c.description) };
        if short {
            let usages: String = c.aliases.iter().map(|u| format!("* `{u}`\n")).collect();
            Self::write(out, &format!("{heading}{description}### Usage\n\n{usages}"));
            return;
        }
        let usages: String =
            std::iter::once(c.long_synopsis()).chain(c.aliases.iter().cloned()).chain(Descriptor::usages(c)).map(|u| format!("* `{u}`\n")).collect();
        Self::write(out, &format!("{heading}{description}### Usage\n\n{usages}"));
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

    /// `describeApplication()`: writes the application (or one namespace) as Markdown.
    pub fn describe_application(out: &ConsoleOutput, app: &DescribedApplication, namespace: Option<&str>, short: bool) {
        let description = ApplicationDescription::new(app, namespace, false);
        let title = Descriptor::application_title(app);
        Self::write(out, &format!("{title}\n{}", "=".repeat(Descriptor::width(&title))));
        for (id, names) in &description.namespaces {
            if id != GLOBAL_NAMESPACE {
                Self::write(out, "\n\n");
                Self::write(out, &format!("**{id}:**"));
            }
            Self::write(out, "\n\n");
            let lines: Vec<String> = names
                .iter()
                .map(|n| {
                    let anchor = description.get_command(n).map(|c| c.name.replace(':', "")).unwrap_or_default();
                    format!("* [`{n}`](#{anchor})")
                })
                .collect();
            Self::write(out, &lines.join("\n"));
        }
        for c in &description.commands {
            Self::write(out, "\n\n");
            Self::describe_command(out, c, short);
        }
    }
}
