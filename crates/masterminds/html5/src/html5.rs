//! `Masterminds\HTML5`: the entry point of the HTML5 parser and serializer.

pub mod elements;
pub mod entities;
pub mod exception;
pub mod instruction_processor;
pub mod parser;
pub mod serializer;

use crate::dom::{Dom, NodeId};
use parser::dom_tree_builder::DOMTreeBuilder;
use parser::scanner::Scanner;
use parser::tokenizer::{CONFORMANT_HTML, CONFORMANT_XML, Tokenizer};
use serializer::output_rules::OutputRules;
use serializer::traverser::Traverser;

/// The options array of HTML5 / DOMTreeBuilder / OutputRules.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// 'encode_entities': the serializer uses htmlentities()
    pub encode_entities: bool,
    /// 'disable_html_ns': elements are created without the XHTML namespace
    pub disable_html_ns: bool,
    /// 'xmlNamespaces': honour xmlns attributes and keep the case of tag names
    pub xml_namespaces: bool,
    /// 'implicit_namespaces' (prefix => URI) known without declaration
    pub implicit_namespaces: Vec<(String, String)>,
    /// 'encoding' of the input (UTF-8 when None)
    pub encoding: Option<String>,
}

/// `Masterminds\HTML5`: the parser and serializer facade, with its default options and the errors of the last parse.
#[derive(Default)]
pub struct HTML5 {
    default_options: Options,
    errors: Vec<String>,
}

impl HTML5 {
    /// HTML5::__construct($defaultOptions)
    pub fn new(default_options: Options) -> Self {
        HTML5 { default_options, errors: vec![] }
    }

    /// HTML5::getOptions().
    pub fn get_options(&self) -> &Options {
        &self.default_options
    }

    /// HTML5::load(): parses a file
    pub fn load(&mut self, file: &str, options: Option<&Options>) -> std::io::Result<Dom> {
        let data = std::fs::read(file)?;
        Ok(self.parse_bytes(&data, options))
    }

    /// HTML5::loadHTML()
    pub fn load_html(&mut self, string: &str, options: Option<&Options>) -> Dom {
        self.parse(string, options)
    }

    /// HTML5::loadHTMLFile()
    pub fn load_html_file(&mut self, file: &str, options: Option<&Options>) -> std::io::Result<Dom> {
        self.load(file, options)
    }

    /// HTML5::loadHTMLFragment(): the owner document and the DOMDocumentFragment node
    pub fn load_html_fragment(&mut self, string: &str, options: Option<&Options>) -> (Dom, NodeId) {
        self.parse_fragment(string, options)
    }

    /// HTML5::getErrors(): the parse errors of the last parse.
    pub fn get_errors(&self) -> &[String] {
        &self.errors
    }

    /// HTML5::hasErrors().
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    /// HTML5::parse()
    pub fn parse(&mut self, input: &str, options: Option<&Options>) -> Dom {
        self.parse_bytes(input.as_bytes(), options)
    }

    fn parse_bytes(&mut self, input: &[u8], options: Option<&Options>) -> Dom {
        self.errors = vec![];
        let options = options.unwrap_or(&self.default_options).clone();
        let mut events = DOMTreeBuilder::new(false, &options);
        run(input, &options, &mut events);
        self.errors = events.get_errors();
        events.document()
    }

    /// HTML5::parseFragment()
    pub fn parse_fragment(&mut self, input: &str, options: Option<&Options>) -> (Dom, NodeId) {
        let options = options.unwrap_or(&self.default_options).clone();
        let mut events = DOMTreeBuilder::new(true, &options);
        run(input.as_bytes(), &options, &mut events);
        self.errors = events.get_errors();
        events.fragment()
    }

    /// HTML5::save(): writes the serialized node to `file`
    pub fn save(&self, dom: &Dom, node: NodeId, file: &str, options: Option<&Options>) -> std::io::Result<()> {
        std::fs::write(file, self.save_html(dom, node, options))
    }

    /// HTML5::saveHTML(): serializes a document, fragment or node
    pub fn save_html(&self, dom: &Dom, node: NodeId, options: Option<&Options>) -> String {
        let options = options.unwrap_or(&self.default_options);
        let mut rules = OutputRules::new(options);
        let trav = Traverser::new(dom, node, options);
        trav.walk(&mut rules);
        rules.into_output()
    }
}

fn run(input: &[u8], options: &Options, events: &mut DOMTreeBuilder) {
    let encoding = options.encoding.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| "UTF-8".into());
    let scanner = Scanner::new(input, &encoding);
    let mode = if options.xml_namespaces { CONFORMANT_XML } else { CONFORMANT_HTML };
    let mut parser = Tokenizer::new(scanner, events, mode);
    parser.parse();
}
