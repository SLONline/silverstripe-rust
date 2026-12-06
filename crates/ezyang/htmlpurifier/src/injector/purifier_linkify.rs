//! `HTMLPurifier_Injector_PurifierLinkify`: injector that converts configuration directive syntax
//! %Namespace.Directive to links

use std::sync::OnceLock;

use regex::Regex;

use crate::config::Config;
use crate::context::Context;
use crate::injector::linkify::split_capture;
use crate::injector::{Injector, InjectorBase, Needed, TokenResult};
use crate::php::PArray;
use crate::token;

/// `HTMLPurifier_Injector_PurifierLinkify`
pub struct PurifierLinkify {
    base: InjectorBase,
    /// the documentation URL (`%s` is the directive)
    pub doc_url: String,
}

impl Default for PurifierLinkify {
    fn default() -> Self {
        Self::new()
    }
}

impl PurifierLinkify {
    /// `new HTMLPurifier_Injector_PurifierLinkify()`
    pub fn new() -> Self {
        PurifierLinkify { base: InjectorBase::new("PurifierLinkify", Needed::with_attrs("a", &["href"])), doc_url: String::new() }
    }
}

fn directive_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)%([a-z0-9]+\.[a-z0-9]+)").unwrap())
}

impl Injector for PurifierLinkify {
    fn base(&self) -> &InjectorBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut InjectorBase {
        &mut self.base
    }
    fn prepare(&mut self, config: &Config, context: &Context) -> Option<String> {
        self.doc_url = config.get_str("AutoFormat.PurifierLinkify.DocURL");
        self.base.prepare(config, context)
    }
    fn handle_text(&mut self, token: &mut TokenResult, _config: &Config, context: &Context) {
        if !self.base.allows_element("a", context) {
            return;
        }
        let Some(tok) = token.token().cloned() else { return };
        let data = tok.borrow().data.clone();
        if !data.contains('%') {
            return;
        }
        let bits = split_capture(directive_regex(), &data);
        let mut out = Vec::new();
        let mut l = false;
        for bit in &bits {
            if !l {
                if !bit.is_empty() {
                    out.push(token::text::make(bit));
                }
            } else {
                let mut attr = PArray::new();
                attr.set("href", self.doc_url.replace("%s", bit));
                out.push(token::start::make("a", attr));
                out.push(token::text::make(&format!("%{bit}")));
                out.push(token::end::make("a"));
            }
            l = !l;
        }
        *token = TokenResult::list(out);
    }
}
