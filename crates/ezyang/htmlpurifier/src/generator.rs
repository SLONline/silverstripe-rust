//! `HTMLPurifier_Generator`: generates HTML from tokens.
//!
//! Todo: Refactor interface so that configuration/context is determined upon instantiation, no need for
//! messy reloading
//! Todo: Make some of the more internal functions protected, and have unit tests work around that

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

use regex::Regex;

use crate::attr_transform::value_str;
use crate::config::Config;
use crate::context::Context;
use crate::html_definition::HTMLDefinition;
use crate::php::{self, PArray, Quotes, Value};
use crate::token::{Token, TokenRef};

/// one `object` on the flash stack (Output.FlashCompat)
struct Flash {
    #[allow(dead_code)]
    attr: PArray<String>,
    param: PArray<String>,
}

/// `HTMLPurifier_Generator`
pub struct Generator {
    /// Whether or not generator should produce XML output.
    xhtml: bool,
    /// :HACK: Whether or not generator should comment the insides of <script> tags.
    script_fix: bool,
    /// Cache of HTMLDefinition during HTML output to determine whether or not attributes should be
    /// minimized.
    def: Rc<HTMLDefinition>,
    /// Cache of %Output.SortAttr.
    sort_attr: bool,
    /// Cache of %Output.FlashCompat.
    flash_compat: bool,
    /// Cache of %Output.FixInnerHTML.
    inner_html_fix: bool,
    /// Stack for keeping track of object information when outputting IE compatibility code.
    flash_stack: RefCell<Vec<Flash>>,
    /// %Core.NormalizeNewlines
    normalize_newlines: bool,
    /// %Output.Newline
    newline: Value,
}

impl Generator {
    /// `new HTMLPurifier_Generator($config, $context)`
    pub fn new(config: &Config, _context: &Context) -> Self {
        let def = config.get_html_definition();
        Generator {
            script_fix: config.get_bool("Output.CommentScriptContents"),
            inner_html_fix: config.get_bool("Output.FixInnerHTML"),
            sort_attr: config.get_bool("Output.SortAttr"),
            flash_compat: config.get_bool("Output.FlashCompat"),
            xhtml: def.doctype.xml,
            def,
            flash_stack: RefCell::new(Vec::new()),
            normalize_newlines: config.get_bool("Core.NormalizeNewlines"),
            newline: config.get("Output.Newline"),
        }
    }

    /// Generates HTML from an array of tokens.
    pub fn generate_from_tokens(&self, tokens: &[TokenRef]) -> String {
        if tokens.is_empty() {
            return String::new();
        }

        // Basic algorithm
        let mut html = String::new();
        let size = tokens.len();
        let mut i = 0;
        while i < size {
            if self.script_fix && tokens[i].borrow().name == "script" && i + 2 < size && tokens[i + 2].borrow().is_end() {
                // script special case
                // the contents of the script block must be ONE token for this to work.
                html.push_str(&self.generate_from_token(&tokens[i].borrow()));
                i += 1;
                html.push_str(&self.generate_script_from_token(&tokens[i].borrow()));
                i += 1;
            }
            html.push_str(&self.generate_from_token(&tokens[i].borrow()));
            i += 1;
        }

        // Tidy cleanup: the tidy extension is not available (the reference PHP has none either), so
        // %Output.TidyFormat has no effect.

        // Normalize newlines to system defined value
        if self.normalize_newlines {
            let nl = match &self.newline {
                Value::Null => "\n".to_string(),
                v => v.to_php_string(),
            };
            if nl != "\n" {
                html = html.replace('\n', &nl);
            }
        }
        html
    }

    /// Generates HTML from a single token.
    pub fn generate_from_token(&self, token: &Token) -> String {
        if token.is_start() {
            let attr = self.generate_attributes(&token.attr, &token.name);
            if self.flash_compat && token.name == "object" {
                self.flash_stack.borrow_mut().push(Flash { attr: token.attr.clone(), param: PArray::new() });
            }
            format!("<{}{}{}>", token.name, if attr.is_empty() { "" } else { " " }, attr)
        } else if token.is_end() {
            // (the IE compatibility code for objects is commented out upstream)
            format!("</{}>", token.name)
        } else if token.is_empty() {
            if self.flash_compat && token.name == "param" {
                let mut stack = self.flash_stack.borrow_mut();
                if let Some(last) = stack.last_mut() {
                    let name = token.attr.get_s("name").map(|v| value_str(v).to_string()).unwrap_or_default();
                    let value = token.attr.get_s("value").map(|v| value_str(v).to_string()).unwrap_or_default();
                    last.param.set(crate::php::Key::from_str(&name), value);
                }
            }
            let attr = self.generate_attributes(&token.attr, &token.name);
            format!("<{}{}{}{}>", token.name, if attr.is_empty() { "" } else { " " }, attr, if self.xhtml { " /" } else { "" })
        } else if token.is_text() {
            self.escape(&token.data, Quotes::No)
        } else if token.is_comment() {
            format!("<!--{}-->", token.data)
        } else {
            String::new()
        }
    }

    /// Special case processor for the contents of script tags
    ///
    /// Warning: This runs into problems if there's already a literal --> somewhere inside the script
    /// contents.
    pub fn generate_script_from_token(&self, token: &Token) -> String {
        if !token.is_text() {
            return self.generate_from_token(token);
        }
        // Thanks <http://lachy.id.au/log/2005/05/script-comments>
        static R: OnceLock<Regex> = OnceLock::new();
        let re = R.get_or_init(|| Regex::new(r"//[\t\n\x0B\x0C\r ]*$").unwrap());
        let data = re.replace(&token.data, "");
        format!("<!--//--><![CDATA[//><!--\n{}\n//--><!]]>", php::trim(&data))
    }

    /// Generates attribute declarations from attribute array.
    ///
    /// Note: This does not include the leading or trailing space.
    pub fn generate_attributes(&self, assoc_array_of_attributes: &PArray<String>, element: &str) -> String {
        let mut html = String::new();
        let mut attrs = assoc_array_of_attributes.clone();
        if self.sort_attr {
            attrs.ksort();
        }
        for (key, value) in attrs.iter() {
            let key = key.as_string();
            let mut value = value_str(value).to_string();
            // Workaround for Internet Explorer innerHTML bug.
            if !self.xhtml {
                // Remove namespaced attributes
                if key.contains(':') {
                    continue;
                }
                // Check if we should minimize the attribute: val="val" -> val
                if !element.is_empty()
                    && self
                        .def
                        .info
                        .get_s(element)
                        .and_then(|e| e.attr.get_s(&key))
                        .and_then(|a| a.def())
                        .is_some_and(|d| d.base().minimized.get())
                {
                    html.push_str(&key);
                    html.push(' ');
                    continue;
                }
            }
            // Workaround for Internet Explorer innerHTML bug.
            // Essentially, Internet Explorer, when calculating
            // innerHTML, omits quotes if there are no instances of
            // angled brackets, quotes or spaces.  However, when parsing
            // HTML (for example, when you assign to innerHTML), it
            // treats backticks as quotes.  Thus,
            //      <img alt="``" />
            // becomes
            //      <img alt=`` />
            // becomes
            //      <img alt='' />
            // Fortunately, all we need to do is trigger an appropriate
            // quoting style, which we do by adding an extra space.
            // This also is consistent with the W3C spec, which states
            // that user agents may ignore leading or trailing
            // whitespace (in fact, most don't, at least for attributes
            // like alt, but an extra space at the end is barely
            // noticeable).  Still, we have a configuration knob for
            // this, since this transformation is not necesary if you
            // don't process user input with innerHTML or you don't plan
            // on supporting Internet Explorer.
            if self.inner_html_fix && value.contains('`') {
                // check if correct quoting style would not already be
                // triggered
                if php::strcspn(&value, "\"' <>", 0) == value.len() {
                    // protect!
                    value.push(' ');
                }
            }
            html.push_str(&format!("{}=\"{}\" ", key, self.escape(&value, Quotes::Compat)));
        }
        php::rtrim(&html).to_string()
    }

    /// Escapes raw text data.
    ///
    /// Todo: This really ought to be protected, but until we have a facility for properly generating
    /// HTML here w/o using tokens, it stays public.
    pub fn escape(&self, string: &str, quote: Quotes) -> String {
        // Workaround for APC bug on Mac Leopard reported by sidepodcast
        // http://htmlpurifier.org/phorum/read.php?3,4823,4846
        php::htmlspecialchars(string, quote)
    }
}
