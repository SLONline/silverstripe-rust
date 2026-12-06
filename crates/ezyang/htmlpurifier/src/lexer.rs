//! `HTMLPurifier_Lexer`: forgivingly lexes HTML (SGML-style) markup into tokens.
//!
//! A lexer parses a string of SGML-style markup and converts them into corresponding tokens. It doesn't
//! check for well-formedness, although its internal mechanism may make this automatic (such as the case
//! of DOMLex). We have several implementations, the ones here are DirectLex (a hand-written parser that
//! is fast and supports line numbers) and DOMLex (the port of the parser PHP's DOM extension uses).

pub mod direct_lex;
pub mod dom_lex;

use std::sync::OnceLock;

use regex::Regex;

use crate::config::Config;
use crate::context::Context;
use crate::encoder::Encoder;
use crate::entity_parser::EntityParser;
use crate::exception;
use crate::php::{self, Level, Quotes, Value};
use crate::token::TokenRef;

/// `HTMLPurifier_Lexer` (the shared state and helpers of every lexer)
pub struct LexerBase {
    entity_parser: EntityParser,
}

impl Default for LexerBase {
    fn default() -> Self {
        Self::new()
    }
}

/// Most common entity to raw value conversion table for special entities.
const SPECIAL_ENTITY2STR: [(&str, &str); 7] =
    [("&quot;", "\""), ("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&#39;", "'"), ("&#039;", "'"), ("&#x27;", "'")];

/// `substr_count($s, '&') - substr_count($s, '& ') - ($s[strlen($s) - 1] === '&' ? 1 : 0)`
fn count_amp(s: &str) -> i64 {
    php::substr_count(s, "&") as i64 - php::substr_count(s, "& ") as i64 - if s.ends_with('&') { 1 } else { 0 }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

impl LexerBase {
    /// `new HTMLPurifier_Lexer()`
    pub fn new() -> Self {
        LexerBase { entity_parser: EntityParser::new() }
    }

    /// `parseText()`
    pub fn parse_text(&self, string: &str, config: &Config) -> String {
        self.parse_data(string, false, config)
    }

    /// `parseAttr()`
    pub fn parse_attr(&self, string: &str, config: &Config) -> String {
        self.parse_data(string, true, config)
    }

    /// Parses special entities into the proper characters.
    ///
    /// This string will translate escaped versions of the special characters into the correct ones.
    pub fn parse_data(&self, string: &str, is_attr: bool, config: &Config) -> String {
        // following functions require at least one character
        if string.is_empty() {
            return String::new();
        }

        // index by name for multiple data; this is faster
        let num_amp = count_amp(string); // To harmonize with SGML
        if num_amp == 0 {
            return string.to_string();
        } // abort if no entities
        let num_esc_amp = php::substr_count(string, "&amp;") as i64;
        let string = php::strtr(string, &SPECIAL_ENTITY2STR);

        // code duplication for sake of optimization, see above
        let num_amp_2 = count_amp(&string);

        if num_amp_2 <= num_esc_amp {
            return string;
        }

        // hmm... now we have some uncommon entities. Use the callback.
        if config.get_bool("Core.LegacyEntityDecoder") {
            self.entity_parser.substitute_special_entities(&string)
        } else if is_attr {
            self.entity_parser.substitute_attr_entities(&string)
        } else {
            self.entity_parser.substitute_text_entities(&string)
        }
    }

    /// Translates CDATA sections into regular sections (through escaping).
    pub fn escape_cdata(string: &str) -> String {
        static R: OnceLock<Regex> = OnceLock::new();
        re(&R, r"(?s)<!\[CDATA\[(.+?)\]\]>")
            .replace_all(string, |c: &regex::Captures| php::htmlspecialchars(&c[1], Quotes::Compat))
            .into_owned()
    }

    /// Special CDATA case that is especially convoluted for <script>
    pub fn escape_commented_cdata(string: &str) -> String {
        static R: OnceLock<Regex> = OnceLock::new();
        re(&R, r"(?s)<!--//--><!\[CDATA\[//><!--(.+?)//--><!\]\]>")
            .replace_all(string, |c: &regex::Captures| php::htmlspecialchars(&c[1], Quotes::Compat))
            .into_owned()
    }

    /// Takes a piece of HTML and normalizes it by converting entities, fixing encoding, extracting
    /// bits, and other good stuff.
    ///
    /// Todo: Consider making protected
    pub fn normalize(&self, html: &str, config: &Config, context: &Context) -> String {
        let mut html = html.to_string();
        // normalize newlines to \n
        if config.get_bool("Core.NormalizeNewlines") {
            html = html.replace("\r\n", "\n");
            html = html.replace('\r', "\n");
        }

        if config.get_bool("HTML.Trusted") {
            // escape convoluted CDATA
            html = Self::escape_commented_cdata(&html);
        }

        // escape CDATA
        html = Self::escape_cdata(&html);

        // extract body from document if applicable
        if config.get_bool("Core.ConvertDocumentToFragment") {
            let e = if config.get_bool("Core.CollectErrors") { Some(context.error_collector.get()) } else { None };
            let new_html = Self::extract_body(&html);
            if let Some(e) = e {
                if new_html != html {
                    e.borrow_mut().send(context, Level::Warning, "Lexer: Extracted body", Vec::new());
                }
            }
            html = new_html;
        }

        // expand entities that aren't the big five
        if config.get_bool("Core.LegacyEntityDecoder") {
            html = self.entity_parser.substitute_non_special_entities(&html);
        }

        // clean into wellformed UTF-8 string for an SGML context: this has
        // to be done after entity expansion because the entities sometimes
        // represent non-SGML characters (horror, horror!)
        html = Encoder::clean_utf8(&html);

        // if processing instructions are to removed, remove them now
        if config.get_bool("Core.RemoveProcessingInstructions") {
            static R: OnceLock<Regex> = OnceLock::new();
            html = re(&R, r"(?s)<\?.+?\?>").replace_all(&html, "").into_owned();
        }

        let hidden_elements = config.get_lookup("Core.HiddenElements");
        if config.get_bool("Core.AggressivelyRemoveScript")
            && !(config.get_bool("HTML.Trusted")
                || !config.get_bool("Core.RemoveScriptContents")
                || !hidden_elements.get_s("script").copied().unwrap_or(false))
        {
            static R: OnceLock<Regex> = OnceLock::new();
            html = re(&R, r"(?i)<script[^>]*>.*?</script>").replace_all(&html, "").into_owned();
        }

        html
    }

    /// Takes a string of HTML (fragment or document) and returns the content
    ///
    /// Todo: Consider making protected
    pub fn extract_body(html: &str) -> String {
        static R: OnceLock<Regex> = OnceLock::new();
        let r = re(&R, r"(?is)(.*?)<body[^>]*>(.*)</body>");
        if let Some(m) = r.captures(html) {
            // Make sure it's not in a comment
            let m1 = &m[1];
            let comment_start = php::strrpos(m1, "<!--");
            let comment_end = php::strrpos(m1, "-->");
            if comment_start.is_none() || comment_end.is_some_and(|e| e > comment_start.unwrap()) {
                return m[2].to_string();
            }
        }
        html.to_string()
    }
}

/// `HTMLPurifier_Lexer` (abstract)
pub trait Lexer {
    /// Whether or not this lexer implements line-number/column-number tracking. If it does, set to true.
    fn tracks_line_numbers(&self) -> bool;
    /// Lexes an HTML string into tokens.
    fn tokenize_html(&self, string: &str, config: &Config, context: &Context) -> Vec<TokenRef>;
}

/// Retrieves or sets the default Lexer as a Prototype Factory.
///
/// By default HTMLPurifier_Lexer_DOMLex will be returned. There are a few exceptions involving special
/// features that only DirectLex implements.
pub fn create(config: &Config) -> Box<dyn Lexer> {
    let lexer = config.get("Core.LexerImpl");

    let needs_tracking = config.get_bool("Core.MaintainLineNumbers") || config.get_bool("Core.CollectErrors");

    let lexer = match lexer {
        Value::Null => {
            if needs_tracking {
                "DirectLex".to_string()
            } else {
                // PHP's DOM extension (with loadHTML) is available
                "DOMLex".to_string()
            }
        }
        // a lexer object: only the lexers of the library can be named
        v => v.to_php_string(),
    };

    // instantiate recognized string names
    let inst: Box<dyn Lexer> = match lexer.as_str() {
        "DOMLex" => Box::new(dom_lex::DOMLex::new()),
        "DirectLex" => Box::new(direct_lex::DirectLex::new()),
        "PH5P" => php::throw("Error", "Class \"HTMLPurifier_Lexer_PH5P\" not found"),
        _ => exception::throw(format!("Cannot instantiate unrecognized Lexer type {}", php::htmlspecialchars(&lexer, Quotes::Both))),
    };

    // once PHP DOM implements native line numbers, or we
    // hack out something using XSLT, remove this stipulation
    if needs_tracking && !inst.tracks_line_numbers() {
        exception::throw(
            "Cannot use lexer that does not support line numbers with Core.MaintainLineNumbers or Core.CollectErrors (use DirectLex instead)",
        );
    }

    inst
}
