//! `HTMLPurifier_AttrTransform_TargetBlank`: adds target="blank" to all outbound links. This transform is
//! only attached if Attr.TargetBlank is TRUE. This works regardless of whether or not Attr.AllowedFrameTargets
//! is set.

use crate::attr_transform::{isset, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;
use crate::uri_parser::URIParser;

/// `HTMLPurifier_AttrTransform_TargetBlank`
#[derive(Clone, Default)]
pub struct TargetBlank {
    parser: URIParser,
}

impl TargetBlank {
    /// `new HTMLPurifier_AttrTransform_TargetBlank()`
    pub fn new() -> Self {
        TargetBlank { parser: URIParser::new() }
    }
}

impl AttrTransform for TargetBlank {
    fn transform(&self, mut attr: PArray<String>, config: &Config, context: &Context) -> PArray<String> {
        if !isset(&attr, "href") {
            return attr;
        }
        // XXX Kind of inefficient
        let url = match self.parser.parse(value_str(attr.get_s("href").unwrap())) {
            None => return attr,
            Some(u) => u,
        };
        // Ignore invalid schemes (e.g. `javascript:`)
        let scheme = match url.get_scheme_obj(config, context) {
            None => return attr,
            Some(s) => s,
        };
        if scheme.props().browsable && !url.is_benign(config, context) {
            attr.set("target", "_blank".to_string());
        }
        attr
    }
}
