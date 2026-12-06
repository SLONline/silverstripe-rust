//! `HTMLPurifier_AttrTransform_TargetNoreferrer`: adds rel="noreferrer" to any links which target a different window
//! than the current one. This is used to prevent malicious websites from silently replacing the original
//! window, which could be used to do phishing. This transform is controlled by %HTML.TargetNoreferrer.

use crate::attr_transform::{isset, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_TargetNoreferrer`
#[derive(Clone, Default)]
pub struct TargetNoreferrer;

impl AttrTransform for TargetNoreferrer {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        let mut rels: Vec<String> = if isset(&attr, "rel") {
            value_str(attr.get_s("rel").unwrap()).split(' ').map(String::from).collect()
        } else {
            Vec::new()
        };
        if isset(&attr, "target") && !rels.iter().any(|r| crate::php::loose_eq_str(r, "noreferrer")) {
            rels.push("noreferrer".into());
        }
        if !rels.is_empty() || isset(&attr, "rel") {
            attr.set("rel", rels.join(" "));
        }
        attr
    }
}
