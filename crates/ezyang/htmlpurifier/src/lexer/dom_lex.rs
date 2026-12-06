//! `HTMLPurifier_Lexer_DOMLex`: parser that uses PHP 5's DOM extension (part of the core).
//!
//! In PHP 5, the DOM XML extension was revamped into DOM and added to the core. It gives us a forgiving
//! HTML parser, which we use to transform the HTML into a DOM, and then into the tokens. Here the DOM
//! comes from the port of the libxml2 HTML parser that DOMDocument::loadHTML runs (crate::libxml).
//!
//! Note: Any empty elements will have empty tokens associated with them, even if this is prohibited by
//! the spec. This is cannot be fixed until the spec comes into play.
//!
//! Note: PHP's DOM extension does not actually parse any entities, we use our own function to do that.
//!
//! Warning: DOM tends to drop whitespace, which may wreak havoc on indenting.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::config::Config;
use crate::context::Context;
use crate::lexer::{Lexer, LexerBase};
use crate::libxml::html_parser::{self, PARSE_HUGE, PARSE_NOBLANKS};
use crate::libxml::tree::{Document, NodeId, NodeType, Parent};
use crate::php::{self, PArray};
use crate::queue::Queue;
use crate::token::TokenRef;
use crate::token_factory::TokenFactory;

/// `HTMLPurifier_Lexer_DOMLex`
#[derive(Default)]
pub struct DOMLex {
    base: LexerBase,
    factory: TokenFactory,
}

/// PHP `empty()` of a string property that may be null
fn php_empty(s: &Option<String>) -> bool {
    match s {
        None => true,
        Some(s) => s.is_empty() || s == "0",
    }
}

impl DOMLex {
    /// `new HTMLPurifier_Lexer_DOMLex()`
    pub fn new() -> Self {
        DOMLex { base: LexerBase::new(), factory: TokenFactory::new() }
    }

    /// Iterative function that tokenizes a node, putting it into an accumulator.
    /// To iterate is human, to recurse divine - L. Peter Deutsch
    fn tokenize_dom(&self, doc: &Document, node: NodeId, tokens: &mut Vec<TokenRef>, config: &Config) {
        let mut level: isize = 0;
        let mut nodes: Vec<Queue<NodeId>> = vec![Queue::new(vec![node])];
        let mut closing_nodes: HashMap<isize, Vec<NodeId>> = HashMap::new();
        loop {
            while !nodes[level as usize].is_empty() {
                let node = nodes[level as usize].shift().expect("non-empty queue"); // FIFO
                let collect = level > 0;
                let need_ending_tag = self.create_start_node(doc, node, tokens, collect, config);
                if need_ending_tag {
                    closing_nodes.entry(level).or_default().push(node);
                }
                let children = &doc.node(node).children;
                if !children.is_empty() {
                    level += 1;
                    let queue = Queue::new(children.clone());
                    if nodes.len() > level as usize {
                        nodes[level as usize] = queue;
                    } else {
                        nodes.push(queue);
                    }
                }
            }
            level -= 1;
            if level != 0 {
                if let Some(closing) = closing_nodes.get_mut(&level) {
                    while let Some(node) = closing.pop() {
                        self.create_end_node(doc, node, tokens);
                    }
                }
            }
            if level <= 0 {
                break;
            }
        }
    }

    /// Portably retrieve the tag name of a node.
    fn get_tag_name(doc: &Document, node: NodeId) -> String {
        doc.node(node).name.clone().unwrap_or_default()
    }

    /// Portably retrieve the data of a node.
    fn get_data(doc: &Document, node: NodeId) -> String {
        doc.node(node).content.clone().unwrap_or_default()
    }

    /// Returns whether the token needs an end token. `collect` says whether start and close are collected,
    /// set to false at first recursion because it's the implicit DIV tag you're dealing with.
    fn create_start_node(
        &self,
        doc: &Document,
        node: NodeId,
        tokens: &mut Vec<TokenRef>,
        collect: bool,
        config: &Config,
    ) -> bool {
        let n = doc.node(node);
        // intercept non element nodes. WE MUST catch all of them, but we're not getting the character
        // reference nodes because those should have been preprocessed
        match n.node_type {
            NodeType::Text => {
                let data = Self::get_data(doc, node); // Handle variable data property
                tokens.push(self.factory.create_text(&data));
                return false;
            }
            NodeType::CDataSection => {
                // undo libxml's special treatment of <script> and <style> tags
                let mut data = Self::get_data(doc, node);
                let script_or_style = tokens.last().is_some_and(|last| {
                    let last = last.borrow();
                    last.is_start() && (last.name == "script" || last.name == "style")
                });
                if script_or_style {
                    let new_data = php::trim(&data).to_string();
                    if new_data.as_bytes().starts_with(b"<!--") {
                        data = new_data[4..].to_string();
                        if data.as_bytes().ends_with(b"-->") {
                            data = data[..data.len() - 3].to_string();
                        } else {
                            // Highly suspicious! Not sure what to do...
                        }
                    }
                }
                tokens.push(self.factory.create_text(&self.base.parse_text(&data, config)));
                return false;
            }
            NodeType::Comment => {
                // this is code is only invoked for comments in script/style in versions of libxml
                // pre-2.6.28 (regular comments, of course, are still handled regularly)
                tokens.push(self.factory.create_comment(&Self::get_data(doc, node)));
                return false;
            }
            NodeType::Element => {}
            // not-well tested: there may be other nodes we have to grab
            _ => return false,
        }
        let attr = if !n.attributes.is_empty() { Self::transform_attr_to_assoc(doc, node) } else { PArray::new() };
        let tag_name = Self::get_tag_name(doc, node); // Handle variable tagName property
        if tag_name.is_empty() || tag_name == "0" {
            return !n.children.is_empty();
        }
        // We still have to make sure that the element actually IS empty
        if n.children.is_empty() {
            if collect {
                tokens.push(self.factory.create_empty(&tag_name, attr));
            }
            false
        } else {
            if collect {
                tokens.push(self.factory.create_start(&tag_name, attr));
            }
            true
        }
    }

    fn create_end_node(&self, doc: &Document, node: NodeId, tokens: &mut Vec<TokenRef>) {
        let tag_name = Self::get_tag_name(doc, node); // Handle variable tagName property
        tokens.push(self.factory.create_end(&tag_name));
    }

    /// Converts a DOMNamedNodeMap of DOMAttr objects into an assoc array.
    fn transform_attr_to_assoc(doc: &Document, node: NodeId) -> PArray<String> {
        let mut array = PArray::new();
        for (name, value) in &doc.node(node).attributes {
            array.set(name.as_str(), value.clone().unwrap_or_default());
        }
        array
    }

    fn armor_entities(string: &str) -> String {
        string.replace('&', "&amp;")
    }

    fn undo_comment_substr(string: &str) -> String {
        php::strtr(string, &[("&amp;", "&"), ("&lt;", "<")])
    }

    /// Wraps an HTML fragment in the necessary HTML
    fn wrap_html(&self, html: &str, config: &Config, _context: &Context, use_div: bool) -> String {
        let def = config.get_html_definition();
        let mut ret = String::new();

        if !php_empty(&def.doctype.dtd_public) || !php_empty(&def.doctype.dtd_system) {
            ret.push_str("<!DOCTYPE html ");
            if !php_empty(&def.doctype.dtd_public) {
                ret.push_str(&format!("PUBLIC \"{}\" ", def.doctype.dtd_public.as_deref().unwrap_or("")));
            }
            if !php_empty(&def.doctype.dtd_system) {
                ret.push_str(&format!("\"{}\" ", def.doctype.dtd_system.as_deref().unwrap_or("")));
            }
            ret.push('>');
        }

        ret.push_str("<html><head>");
        ret.push_str("<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\" />");
        // No protection if $html contains a stray </div>!
        ret.push_str("</head><body>");
        if use_div {
            ret.push_str("<div>");
        }
        ret.push_str(html);
        if use_div {
            ret.push_str("</div>");
        }
        ret.push_str("</body></html>");
        ret
    }

    fn aggressively_fix_lt(&self, html: &str) -> String {
        static RE: OnceLock<Regex> = OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"<([^a-zA-Z!/])").expect("regex"));
        let mut html = Self::manipulate_html_comments(html, Self::armor_entities);
        loop {
            let old = html.clone();
            html = re.replace_all(&html, "&lt;${1}").into_owned();
            if html == old {
                break;
            }
        }
        Self::manipulate_html_comments(&html, Self::undo_comment_substr)
    }

    /// Modify HTML comments in the given HTML content using a callback.
    fn manipulate_html_comments(html: &str, callback: fn(&str) -> String) -> String {
        let mut html = html.to_string();
        let mut offset = 0usize;
        let start_tag = "<!--";
        let end_tag = "-->";

        while let Some(start_pos) = php::find_bytes(&html.as_bytes()[offset.min(html.len())..], start_tag.as_bytes())
            .map(|p| p + offset)
        {
            let start_pos = start_pos + start_tag.len(); // Move past `<!--`
            let Some(end_pos) = php::find_bytes(&html.as_bytes()[start_pos..], end_tag.as_bytes()).map(|p| p + start_pos)
            else {
                // No matching ending comment tag found
                break;
            };

            // Extract the original comment content
            let comment_content = &html[start_pos..end_pos];

            // Apply the callback to the comment content
            let new_comment_content = callback(comment_content);

            // Reconstruct the entire comment with the new content
            let new_comment = format!("{start_tag}{new_comment_content}{end_tag}");

            // Replace the old comment in the HTML content with the new one
            html = format!("{}{}{}", &html[..start_pos - start_tag.len()], new_comment, &html[end_pos + end_tag.len()..]);

            // Move offset to the end of the new comment for the next iteration
            let found = php::find_bytes(&html.as_bytes()[offset.min(html.len())..], new_comment.as_bytes())
                .map(|p| p + offset)
                .unwrap_or(0);
            offset = found + new_comment.len();
        }

        html
    }
}

impl Lexer for DOMLex {
    fn tracks_line_numbers(&self) -> bool {
        false
    }

    fn tokenize_html(&self, html: &str, config: &Config, context: &Context) -> Vec<TokenRef> {
        let mut html = self.base.normalize(html, config, context);

        // attempt to armor stray angled brackets that cannot possibly form tags and thus are probably
        // being used as emoticons
        if config.get_bool("Core.AggressivelyFixLt") {
            html = self.aggressively_fix_lt(&html);
        }

        // preprocess html, essential for UTF-8
        let html = self.wrap_html(&html, config, context, true);

        let mut options = 0;
        if config.get_bool("Core.AllowParseManyTags") {
            options |= PARSE_HUGE;
        }
        if config.get_bool("Core.RemoveBlanks") {
            options |= PARSE_NOBLANKS;
        }

        // errors are muted (muteErrorHandler)
        let mut doc = html_parser::load_html(&html, options);

        let html_el = doc.first_element_by_tag_name(Parent::Document, "html").expect("<html>");
        let body = doc.first_element_by_tag_name(Parent::Node(html_el), "body").expect("<body>");

        let div = doc.first_element_by_tag_name(Parent::Node(body), "div").expect("<div>");
        let mut tokens = Vec::new();
        self.tokenize_dom(&doc, div, &mut tokens, config);
        // If the div has a sibling, that means we tripped across a premature </div> tag. So remove the div
        // we parsed, and then tokenize the rest of body. We can't tokenize the sibling directly as we'll
        // lose the tags in that case.
        if doc.next_sibling(div).is_some() {
            doc.remove_child(body, div);
            self.tokenize_dom(&doc, body, &mut tokens, config);
        }
        tokens
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manipulate_html_comments_armors_only_comments() {
        let out = DOMLex::manipulate_html_comments("a&<!--x&y-->b&<!--z", DOMLex::armor_entities);
        assert_eq!(out, "a&<!--x&amp;y-->b&<!--z");
    }

    #[test]
    fn aggressively_fix_lt() {
        let lex = DOMLex::new();
        assert_eq!(lex.aggressively_fix_lt("a <3 b <b>c</b> <!-- <3 -->"), "a &lt;3 b <b>c</b> <!-- <3 -->");
    }
}
