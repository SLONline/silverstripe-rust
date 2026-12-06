//! `SilverStripe\Forms\HTMLEditor\HTMLEditorSanitiser` – cleans HTML from the editor by the element rules of an
//! HTMLEditorConfig: removes disallowed elements (keeping their content, except script/style) and attributes,
//! sets default/forced attribute values, substitutes elements (b → strong) and runs XssSanitiser on each element.
//!
//! Kept 1:1 with PHP's DOM behaviour: the elements are a snapshot of `//body//*`, so elements that were moved or
//! detached are still processed, and the substitution moves only the first attribute and the first child (PHP's
//! foreach over a live attribute/child list stops when the moved node has no next sibling).

use html5::dom::{NodeData, NodeId};

use super::html_editor_config::HTMLEditorConfig;
use super::html_editor_element_rule::php_truthy;
use super::html_editor_rule_set::HTMLEditorRuleSet;
use crate::core::xss_sanitiser::XssSanitiser;
use crate::view::parsers::html_value::HtmlValue;

/// `private static string $link_rel_value`
pub const LINK_REL_VALUE: Option<&str> = Some("noopener noreferrer");

/// `HTMLEditorSanitiser`: cleans HTML by the element rules of an HTMLEditorConfig.
pub struct HTMLEditorSanitiser {
    rule_set: HTMLEditorRuleSet,
}

impl HTMLEditorSanitiser {
    /// HTMLEditorSanitiser::__construct(HTMLEditorConfig $config)
    pub fn new(config: &dyn HTMLEditorConfig) -> HTMLEditorSanitiser {
        HTMLEditorSanitiser { rule_set: config.get_element_rule_set() }
    }

    /// HTMLEditorSanitiser::sanitise()
    pub fn sanitise(&self, html: &mut HtmlValue) {
        let link_rel_value = LINK_REL_VALUE;
        // no specific attributes or elements are denied: the element rules handle that
        let xss_sanitiser = XssSanitiser { elements_to_remove: vec![], attributes_to_remove: vec![], ..XssSanitiser::default() };
        let Some(body) = html.body() else { return };
        let elements: Vec<NodeId> = html.dom.descendants(body).into_iter().filter(|&n| html.dom.is_element(n)).collect();
        let global = self.rule_set.get_global_rule();

        for mut el in elements {
            let tag = html.dom.tag_name(el).unwrap_or("").to_string();
            if !self.rule_set.is_element_allowed(&html.dom, el) {
                if let Some(parent) = html.dom.parent(el) {
                    // script and style lose their content, other elements are replaced by their children
                    if tag != "script" && tag != "style" {
                        for child in html.dom.nodes[el].children.clone() {
                            html.dom.insert_before(parent, child, el);
                        }
                    }
                    html.dom.detach(el);
                }
            } else {
                let rule = self.rule_set.get_rule_for_element(&tag).expect("allowed element has a rule");
                // `$el->nodeValue = '&nbsp;'` (the entity is parsed)
                if rule.get_pad_empty() && html.dom.nodes[el].children.is_empty() {
                    let text = html.dom.create(NodeData::Text("\u{a0}".into()));
                    html.dom.append(el, text);
                }

                // default and forced values (pattern rules have neither)
                for attribute_rule in rule.get_attribute_rules() {
                    if attribute_rule.get_name_is_pattern() {
                        continue;
                    }
                    let name = attribute_rule.get_name();
                    if let Some(default) = attribute_rule.get_default_value() {
                        if !html.dom.attr(el, name).is_some_and(php_truthy) {
                            html.dom.set_attr(el, name, default);
                        }
                    }
                    if let Some(forced) = attribute_rule.get_forced_value() {
                        html.dom.set_attr(el, name, forced);
                    }
                }

                // the attributes that are not allowed, last first
                let attrs = match &html.dom.nodes[el].data {
                    NodeData::Element { attrs, .. } => attrs.clone(),
                    _ => vec![],
                };
                for (name, value) in attrs.iter().rev() {
                    if !rule.is_attribute_allowed(name, value, Some(global)) {
                        if let NodeData::Element { attrs, .. } = &mut html.dom.nodes[el].data {
                            attrs.retain(|(k, _)| k != name);
                        }
                    }
                }

                // substitution (b → strong): only the first attribute and child are moved, as in PHP
                if !rule.get_name_is_pattern() && rule.get_name() != tag {
                    let first_attr = match &mut html.dom.nodes[el].data {
                        NodeData::Element { attrs, .. } if !attrs.is_empty() => vec![attrs.remove(0)],
                        _ => vec![],
                    };
                    let replacement = html.dom.create_element(rule.get_name(), first_attr);
                    if let Some(&child) = html.dom.nodes[el].children.first() {
                        html.dom.append(replacement, child);
                    }
                    if let Some(parent) = html.dom.parent(el) {
                        html.dom.insert_before(parent, replacement, el);
                        html.dom.detach(el);
                    }
                    el = replacement;
                }

                xss_sanitiser.sanitise_element(html, el);
            }

            if html.dom.tag_name(el) == Some("a") {
                if let Some(value) = link_rel_value {
                    add_rel_value(html, el, value);
                }
            }
        }
    }
}

/// HTMLEditorSanitiser::addRelValue()
fn add_rel_value(html: &mut HtmlValue, el: NodeId, link_rel_value: &str) {
    let target = html.dom.attr(el, "target").is_some_and(php_truthy);
    let rel = html.dom.attr(el, "rel").unwrap_or("").to_string();
    if target && rel != link_rel_value {
        // "open link in new window"
        if !link_rel_value.is_empty() {
            html.dom.set_attr(el, "rel", link_rel_value);
        } else {
            remove_attr(html, el, "rel");
        }
    } else if rel == link_rel_value && !target {
        // the new window option was unchecked
        remove_attr(html, el, "rel");
    }
}

fn remove_attr(html: &mut HtmlValue, el: NodeId, name: &str) {
    if let NodeData::Element { attrs, .. } = &mut html.dom.nodes[el].data {
        attrs.retain(|(k, _)| k != name);
    }
}
