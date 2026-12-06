//! Symfony\Component\Console\Descriptor\XmlDescriptor – `--format=xml` (DOMDocument::saveXML()
//! with formatOutput)

use super::application_description::ApplicationDescription;
use super::descriptor::{DefaultValue, DescribedApplication, Descriptor};
use crate::cli::console::{ConsoleCommand, ConsoleOutput, InputArgument, InputOption, OptionMode};

/// A DOM element: attributes, then either text or child elements
struct Node {
    name: &'static str,
    attributes: Vec<(&'static str, String)>,
    text: Option<String>,
    children: Vec<Node>,
}

impl Node {
    fn new(name: &'static str) -> Node {
        Node { name, attributes: vec![], text: None, children: vec![] }
    }

    fn attr(mut self, name: &'static str, value: impl Into<String>) -> Node {
        self.attributes.push((name, value.into()));
        self
    }

    fn text(mut self, text: impl Into<String>) -> Node {
        self.text = Some(text.into());
        self
    }

    fn child(mut self, child: Node) -> Node {
        self.children.push(child);
        self
    }

    /// libxml's text escaping
    fn escape_text(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\r', "&#13;")
    }

    /// libxml's attribute escaping
    fn escape_attr(s: &str) -> String {
        Self::escape_text(s).replace('"', "&quot;").replace('\n', "&#10;").replace('\t', "&#9;")
    }

    /// xmlNodeDumpOutput() with indentation: elements holding text stay on one line
    fn dump(&self, out: &mut String, level: usize) {
        let indent = "  ".repeat(level);
        out.push_str(&indent);
        out.push('<');
        out.push_str(self.name);
        for (k, v) in &self.attributes {
            out.push_str(&format!(" {k}=\"{}\"", Self::escape_attr(v)));
        }
        match &self.text {
            Some(t) => out.push_str(&format!(">{}</{}>\n", Self::escape_text(t), self.name)),
            None if self.children.is_empty() => out.push_str("/>\n"),
            None => {
                out.push_str(">\n");
                for c in &self.children {
                    c.dump(out, level + 1);
                }
                out.push_str(&format!("{indent}</{}>\n", self.name));
            }
        }
    }
}

/// Symfony `XmlDescriptor`: `--format=xml`.
pub struct XmlDescriptor;

impl XmlDescriptor {
    /// `describeApplication()`: `described_namespace` as given, `namespace` as `findNamespace()` resolved it.
    pub fn describe_application(out: &ConsoleOutput, app: &DescribedApplication, described_namespace: Option<&str>, namespace: Option<&str>, short: bool) {
        Self::write_document(out, &Self::get_application_document(app, described_namespace, namespace, short));
    }

    /// `describeCommand()`: writes the command as an XML document.
    pub fn describe_command(out: &ConsoleOutput, c: &ConsoleCommand, short: bool) {
        Self::write_document(out, &Self::get_command_document(c, short));
    }

    fn write_document(out: &ConsoleOutput, root: &Node) {
        let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        root.dump(&mut s, 0);
        out.write_raw(&s);
    }

    fn bit(b: bool) -> &'static str {
        if b {
            "1"
        } else {
            "0"
        }
    }

    fn get_input_definition_nodes(options: &[InputOption], arguments: &[InputArgument]) -> Vec<Node> {
        let mut arguments_xml = Node::new("arguments");
        for a in arguments {
            arguments_xml = arguments_xml.child(Self::get_input_argument_document(a));
        }
        let mut options_xml = Node::new("options");
        for o in options {
            for n in Self::get_input_option_document(o) {
                options_xml = options_xml.child(n);
            }
        }
        vec![arguments_xml, options_xml]
    }

    fn get_command_document(c: &ConsoleCommand, short: bool) -> Node {
        let mut command = Node::new("command").attr("id", c.name.clone()).attr("name", c.name.clone()).attr("hidden", Self::bit(c.hidden));
        let usages: Vec<String> = if short {
            c.aliases.clone()
        } else {
            std::iter::once(c.long_synopsis()).chain(c.aliases.iter().cloned()).chain(Descriptor::usages(c)).collect()
        };
        let mut usages_xml = Node::new("usages");
        for u in usages {
            usages_xml = usages_xml.child(Node::new("usage").text(u));
        }
        command = command.child(usages_xml).child(Node::new("description").text(c.description.replace('\n', "\n ")));
        if !short {
            command = command.child(Node::new("help").text(c.processed_help().replace('\n', "\n ")));
            for n in Self::get_input_definition_nodes(&Descriptor::merged_options(c), &c.arguments) {
                command = command.child(n);
            }
        }
        command
    }

    fn get_application_document(app: &DescribedApplication, described_namespace: Option<&str>, namespace: Option<&str>, short: bool) -> Node {
        let mut root = Node::new("symfony");
        if app.name != "UNKNOWN" {
            root = root.attr("name", app.name.clone());
            if app.version != "UNKNOWN" {
                root = root.attr("version", app.version.clone());
            }
        }
        let description = ApplicationDescription::new(app, namespace, true);
        let given = described_namespace.filter(|n| !n.is_empty() && *n != "0");
        let mut commands_xml = Node::new("commands");
        if let Some(ns) = given {
            commands_xml = commands_xml.attr("namespace", ns);
        }
        for c in &description.commands {
            commands_xml = commands_xml.child(Self::get_command_document(c, short));
        }
        root = root.child(commands_xml);
        if given.is_none() {
            let mut namespaces_xml = Node::new("namespaces");
            for (id, names) in &description.namespaces {
                let mut ns = Node::new("namespace").attr("id", id.clone());
                for n in names {
                    ns = ns.child(Node::new("command").text(n.clone()));
                }
                namespaces_xml = namespaces_xml.child(ns);
            }
            root = root.child(namespaces_xml);
        }
        root
    }

    fn defaults_node(v: &DefaultValue) -> Node {
        // is_array ? default : (is_bool ? [var_export] : (default ? [default] : []))
        let values: Vec<String> = match v {
            DefaultValue::Array(items) => items.clone(),
            DefaultValue::Bool(b) => vec![Descriptor::var_export(&DefaultValue::Bool(*b))],
            DefaultValue::Str(s) if !s.is_empty() && s != "0" => vec![s.clone()],
            _ => vec![],
        };
        let mut defaults = Node::new("defaults");
        for d in values {
            defaults = defaults.child(Node::new("default").text(d));
        }
        defaults
    }

    fn get_input_argument_document(a: &InputArgument) -> Node {
        Node::new("argument")
            .attr("name", a.name)
            .attr("is_required", Self::bit(a.required))
            .attr("is_array", Self::bit(a.is_array))
            .child(Node::new("description").text(a.description))
            .child(Self::defaults_node(&Descriptor::argument_default(a)))
    }

    fn get_input_option_document(o: &InputOption) -> Vec<Node> {
        let mut option = Node::new("option").attr("name", format!("--{}", o.name));
        match o.shortcut {
            Some(s) if s.contains('|') => {
                let first = s.split('|').next().unwrap_or("");
                option = option.attr("shortcut", format!("-{first}")).attr("shortcuts", format!("-{}", s.replace('|', "|-")));
            }
            Some(s) => option = option.attr("shortcut", format!("-{s}")),
            None => option = option.attr("shortcut", ""),
        }
        option = option
            .attr("accept_value", Self::bit(o.accept_value()))
            .attr("is_value_required", Self::bit(o.is_value_required()))
            .attr("is_multiple", Self::bit(o.is_array))
            .child(Node::new("description").text(o.description.clone()));
        if o.accept_value() {
            option = option.child(Self::defaults_node(&Descriptor::option_default(o)));
        }
        let mut out = vec![option];
        if o.mode == OptionMode::Negatable {
            out.push(
                Node::new("option")
                    .attr("name", format!("--no-{}", o.name))
                    .attr("shortcut", "")
                    .attr("accept_value", "0")
                    .attr("is_value_required", "0")
                    .attr("is_multiple", "0")
                    .child(Node::new("description").text(format!("Negate the \"--{}\" option", o.name))),
            );
        }
        out
    }
}
