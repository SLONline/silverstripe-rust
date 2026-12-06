//! `HTMLPurifier_AttrTransform_Nofollow`: adds rel="nofollow" to all outbound links. This transform is
//! only attached if Attr.Nofollow is TRUE.

use crate::attr_transform::{isset, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;
use crate::uri_parser::URIParser;

/// `HTMLPurifier_AttrTransform_Nofollow`
#[derive(Clone, Default)]
pub struct Nofollow {
    parser: URIParser,
}

impl Nofollow {
    /// `new HTMLPurifier_AttrTransform_Nofollow()`
    pub fn new() -> Self {
        Nofollow { parser: URIParser::new() }
    }
}

impl AttrTransform for Nofollow {
    fn transform(&self, mut attr: PArray<String>, config: &Config, context: &Context) -> PArray<String> {
        if !isset(&attr, "href") {
            return attr;
        }
        // XXX Kind of inefficient
        let url = match self.parser.parse(value_str(attr.get_s("href").unwrap())) {
            None => return attr,
            Some(u) => u,
        };
        let browsable = url.get_scheme_obj(config, context).map(|s| s.props().browsable).unwrap_or(false);
        if browsable && !url.is_local(config, context) {
            if isset(&attr, "rel") {
                let mut rels: Vec<String> = value_str(attr.get_s("rel").unwrap()).split(' ').map(String::from).collect();
                if !rels.iter().any(|r| crate::php::loose_eq_str(r, "nofollow")) {
                    rels.push("nofollow".into());
                }
                attr.set("rel", rels.join(" "));
            } else {
                attr.set("rel", "nofollow".to_string());
            }
        }
        attr
    }
}
