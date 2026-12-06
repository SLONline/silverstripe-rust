//! `Masterminds\HTML5\Parser\TreeBuildingRules`: the handful of implied-end-tag rules the
//! DOMTreeBuilder applies to li, dt/dd, rt/rp, optgroup, option, tr, td/th and table sections.

use crate::dom::{Dom, NodeId};

/// `Masterminds\HTML5\Parser\TreeBuildingRules`.
#[derive(Default)]
pub struct TreeBuildingRules;

const TAGS: &[&str] = &["li", "dd", "dt", "rt", "rp", "tr", "th", "td", "thead", "tfoot", "tbody", "table", "optgroup", "option"];

impl TreeBuildingRules {
    /// TreeBuildingRules::hasRules().
    pub fn has_rules(&self, tagname: &str) -> bool {
        TAGS.contains(&tagname)
    }

    /// Inserts `new` (as a sibling of `current` when it closes it) and returns the new current node.
    pub fn evaluate(&self, dom: &mut Dom, new: NodeId, current: NodeId) -> NodeId {
        let matches: &[&str] = match dom.tag_name(new).unwrap_or("") {
            "li" => &["li"],
            "dt" | "dd" => &["dt", "dd"],
            "rt" | "rp" => &["rt", "rp"],
            "optgroup" => &["optgroup"],
            "option" => &["option"],
            "tr" => &["tr"],
            "td" | "th" => &["th", "td"],
            "tbody" | "thead" | "tfoot" | "table" => &["thead", "tfoot", "tbody"],
            _ => return current,
        };
        self.close_if_current_matches(dom, new, current, matches)
    }

    fn close_if_current_matches(&self, dom: &mut Dom, ele: NodeId, current: NodeId, matches: &[&str]) -> NodeId {
        match dom.tag_name(current) {
            Some(t) if matches.contains(&t) => {
                let parent = dom.parent(current).unwrap_or(crate::dom::DOCUMENT);
                dom.append(parent, ele);
            }
            _ => dom.append(current, ele),
        }
        ele
    }
}
