//! `HTMLPurifier_Injector_Linkify`: injector that converts http, https and ftp text URLs to actual links.

use std::sync::OnceLock;

use regex::Regex;

use crate::config::Config;
use crate::context::Context;
use crate::injector::{Injector, InjectorBase, Needed, TokenResult};
use crate::php::PArray;
use crate::token;

/// `HTMLPurifier_Injector_Linkify`
pub struct Linkify {
    base: InjectorBase,
}

impl Default for Linkify {
    fn default() -> Self {
        Self::new()
    }
}

impl Linkify {
    /// `new HTMLPurifier_Injector_Linkify()`
    pub fn new() -> Self {
        Linkify { base: InjectorBase::new("Linkify", Needed::with_attrs("a", &["href"])) }
    }
}

/// The URL pattern (PCRE `/iu`: `\w`, `\d`, `\s` and `\b` are ASCII, letters fold case by Unicode)
fn url_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        let s = r"[\t\n\x0B\x0C\r ]";
        let ns = r"[^\t\n\x0B\x0C\r ()<>]";
        let pattern = format!(
            r#"(?i)(?-u:\b)((?:[a-z][A-Za-z0-9_\-]+:(?:/{{1,3}}|[a-z0-9%])|www[0-9]{{0,3}}[.]|[a-z0-9.\-]+[.][a-z]{{2,4}}/)(?:{ns}|\((?:{ns}|(?:\({ns}+\)))*\))+(?:\((?:{ns}|(?:\({ns}+\)))*\)|[^\t\n\x0B\x0C\r `!()\[\]{{}};:'".,<>?\x{{00ab}}\x{{00bb}}\x{{201c}}\x{{201d}}\x{{2018}}\x{{2019}}]))"#
        );
        let _ = s;
        Regex::new(&pattern).unwrap()
    })
}

/// `preg_split($re, $data, -1, PREG_SPLIT_DELIM_CAPTURE)` with one capturing group
pub(crate) fn split_capture(re: &Regex, data: &str) -> Vec<String> {
    let mut bits = Vec::new();
    let mut last = 0;
    for caps in re.captures_iter(data) {
        let m = caps.get(0).unwrap();
        bits.push(data[last..m.start()].to_string());
        if let Some(g) = caps.get(1) {
            bits.push(g.as_str().to_string());
        }
        last = m.end();
    }
    bits.push(data[last..].to_string());
    bits
}

impl Injector for Linkify {
    fn base(&self) -> &InjectorBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut InjectorBase {
        &mut self.base
    }
    fn handle_text(&mut self, token: &mut TokenResult, _config: &Config, context: &Context) {
        if !self.base.allows_element("a", context) {
            return;
        }
        let Some(tok) = token.token().cloned() else { return };
        let data = tok.borrow().data.clone();
        if !data.contains("://") {
            // our really quick heuristic failed, abort
            // this may not work so well if we want to match things like "google.com", but then again,
            // most people don't
            return;
        }

        // there is/are URL(s). Let's split the string.
        // We use this regex:
        // https://gist.github.com/gruber/249502
        // but with @cscott's backtracking fix and also
        // the Unicode characters un-Unicodified.
        let bits = split_capture(url_regex(), &data);

        let mut out = Vec::new();
        let mut l = false;
        for bit in &bits {
            if !l {
                if !bit.is_empty() {
                    out.push(token::text::make(bit));
                }
            } else {
                let mut attr = PArray::new();
                attr.set("href", bit.clone());
                out.push(token::start::make("a", attr));
                out.push(token::text::make(bit));
                out.push(token::end::make("a"));
            }
            l = !l;
        }
        *token = TokenResult::list(out);
    }
}
