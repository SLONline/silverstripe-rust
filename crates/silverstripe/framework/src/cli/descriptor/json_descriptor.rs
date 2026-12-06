//! Symfony\Component\Console\Descriptor\JsonDescriptor – `--format=json`

use super::application_description::ApplicationDescription;
use super::descriptor::{DefaultValue, DescribedApplication, Descriptor};
use crate::cli::console::{ConsoleCommand, ConsoleOutput, InputArgument, InputOption, OptionMode};

/// A PHP value as json_encode() writes it (arrays keep their order)
enum Json {
    Null,
    Bool(bool),
    Str(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

impl Json {
    fn s(s: &str) -> Json {
        Json::Str(s.to_string())
    }

    fn from_default(v: &DefaultValue) -> Json {
        match v {
            DefaultValue::Null => Json::Null,
            DefaultValue::Bool(b) => Json::Bool(*b),
            DefaultValue::Str(s) => Json::s(s),
            DefaultValue::Array(items) => Json::List(items.iter().map(|i| Json::s(i)).collect()),
        }
    }

    /// json_encode($data) with no flags: `/` and non-ASCII characters escaped, an empty array as []
    fn encode(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Str(s) => {
                out.push('"');
                for ch in s.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '/' => out.push_str("\\/"),
                        '\u{8}' => out.push_str("\\b"),
                        '\u{c}' => out.push_str("\\f"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                            let mut buf = [0u16; 2];
                            for unit in c.encode_utf16(&mut buf) {
                                out.push_str(&format!("\\u{:04x}", unit));
                            }
                        }
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Json::List(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.encode(out);
                }
                out.push(']');
            }
            Json::Map(entries) if entries.is_empty() => out.push_str("[]"),
            Json::Map(entries) => {
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    Json::s(k).encode(out);
                    out.push(':');
                    v.encode(out);
                }
                out.push('}');
            }
        }
    }
}

/// Symfony `JsonDescriptor`: `--format=json`.
pub struct JsonDescriptor;

impl JsonDescriptor {
    /// describeApplication(): `described_namespace` as given, `namespace` as findNamespace() resolved it
    pub fn describe_application(out: &ConsoleOutput, app: &DescribedApplication, described_namespace: Option<&str>, namespace: Option<&str>, short: bool) {
        let description = ApplicationDescription::new(app, namespace, true);
        let commands = description.commands.iter().map(|c| Self::get_command_data(c, short)).collect();
        let mut data = vec![];
        if app.name != "UNKNOWN" {
            let mut application = vec![("name".to_string(), Json::s(&app.name))];
            if app.version != "UNKNOWN" {
                application.push(("version".into(), Json::s(&app.version)));
            }
            data.push(("application".to_string(), Json::Map(application)));
        }
        data.push(("commands".into(), Json::List(commands)));
        match described_namespace.filter(|n| !n.is_empty() && *n != "0") {
            Some(ns) => data.push(("namespace".into(), Json::s(ns))),
            None => data.push((
                "namespaces".into(),
                Json::List(
                    description
                        .namespaces
                        .iter()
                        .map(|(id, names)| Json::Map(vec![("id".into(), Json::s(id)), ("commands".into(), Json::List(names.iter().map(|n| Json::s(n)).collect()))]))
                        .collect(),
                ),
            )),
        }
        Self::write_data(out, &Json::Map(data));
    }

    /// `describeCommand()`: writes the command as JSON.
    pub fn describe_command(out: &ConsoleOutput, c: &ConsoleCommand, short: bool) {
        Self::write_data(out, &Self::get_command_data(c, short));
    }

    fn write_data(out: &ConsoleOutput, data: &Json) {
        let mut s = String::new();
        data.encode(&mut s);
        out.write_raw(&s);
    }

    /// preg_replace('/\s*[\r\n]\s*/', ' ', $description)
    fn one_line(s: &str) -> String {
        regex::Regex::new(r"\s*[\r\n]\s*").unwrap().replace_all(s, " ").into_owned()
    }

    fn get_input_argument_data(a: &InputArgument) -> Json {
        Json::Map(vec![
            ("name".into(), Json::s(a.name)),
            ("is_required".into(), Json::Bool(a.required)),
            ("is_array".into(), Json::Bool(a.is_array)),
            ("description".into(), Json::s(&Self::one_line(a.description))),
            ("default".into(), Json::from_default(&Descriptor::argument_default(a))),
        ])
    }

    fn get_input_option_data(o: &InputOption, negated: bool) -> Json {
        if negated {
            let default = match Descriptor::option_default(o) {
                DefaultValue::Null => Json::Null,
                DefaultValue::Bool(b) => Json::Bool(!b),
                DefaultValue::Str(s) => Json::Bool(s.is_empty() || s == "0"),
                DefaultValue::Array(items) => Json::Bool(items.is_empty()),
            };
            return Json::Map(vec![
                ("name".into(), Json::Str(format!("--no-{}", o.name))),
                ("shortcut".into(), Json::s("")),
                ("accept_value".into(), Json::Bool(false)),
                ("is_value_required".into(), Json::Bool(false)),
                ("is_multiple".into(), Json::Bool(false)),
                ("description".into(), Json::Str(format!("Negate the \"--{}\" option", o.name))),
                ("default".into(), default),
            ]);
        }
        Json::Map(vec![
            ("name".into(), Json::Str(format!("--{}", o.name))),
            ("shortcut".into(), Json::Str(o.shortcut.map(|s| format!("-{}", s.replace('|', "|-"))).unwrap_or_default())),
            ("accept_value".into(), Json::Bool(o.accept_value())),
            ("is_value_required".into(), Json::Bool(o.is_value_required())),
            ("is_multiple".into(), Json::Bool(o.is_array)),
            ("description".into(), Json::s(&Self::one_line(&o.description))),
            ("default".into(), Json::from_default(&Descriptor::option_default(o))),
        ])
    }

    fn get_input_definition_data(options: &[InputOption], arguments: &[InputArgument]) -> Json {
        let arguments = arguments.iter().map(|a| (a.name.to_string(), Self::get_input_argument_data(a))).collect();
        let mut input_options = vec![];
        for o in options {
            input_options.push((o.name.to_string(), Self::get_input_option_data(o, false)));
            if o.mode == OptionMode::Negatable {
                input_options.push((format!("no-{}", o.name), Self::get_input_option_data(o, true)));
            }
        }
        Json::Map(vec![("arguments".into(), Json::Map(arguments)), ("options".into(), Json::Map(input_options))])
    }

    fn get_command_data(c: &ConsoleCommand, short: bool) -> Json {
        let mut data = vec![("name".to_string(), Json::s(&c.name)), ("description".into(), Json::s(&c.description))];
        if short {
            data.push(("usage".into(), Json::List(c.aliases.iter().map(|a| Json::s(a)).collect())));
        } else {
            let usage = std::iter::once(c.long_synopsis()).chain(Descriptor::usages(c)).chain(c.aliases.iter().cloned());
            data.push(("usage".into(), Json::List(usage.map(|u| Json::Str(u)).collect())));
            data.push(("help".into(), Json::Str(c.processed_help())));
            data.push(("definition".into(), Self::get_input_definition_data(&Descriptor::merged_options(c), &c.arguments)));
        }
        data.push(("hidden".into(), Json::Bool(c.hidden)));
        Json::Map(data)
    }
}
