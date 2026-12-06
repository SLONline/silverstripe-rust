//! `SilverStripe\Forms\HTMLEditor\HTMLEditorRuleSet` – the element rules of an HTML editor config (which
//! elements and attributes are allowed, element substitutions).

use super::html_editor_element_rule::{HTMLEditorElementRule, GLOBAL_NAME};

#[derive(Clone, Debug, PartialEq)]
/// `HTMLEditorRuleSet`: the global rule, the element rules and the element substitutions.
pub struct HTMLEditorRuleSet {
    global_rule: HTMLEditorElementRule,
    /// `$elementRules` / `$elementPatternRules` (PHP arrays keyed by name: insertion order)
    element_rules: Vec<HTMLEditorElementRule>,
    element_pattern_rules: Vec<HTMLEditorElementRule>,
    /// `$elementSubstitutionRules` (from => to)
    element_substitution_rules: Vec<(String, String)>,
}

impl Default for HTMLEditorRuleSet {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLEditorRuleSet {
    /// HTMLEditorRuleSet::nameIsPattern()
    pub fn name_is_pattern(name: &str) -> bool {
        name.contains(['*', '?', '+'])
    }

    /// HTMLEditorRuleSet::patternToRegex()
    pub fn pattern_to_regex(pattern: &str) -> String {
        let mut out = String::from("/^");
        for c in pattern.chars() {
            if matches!(c, '?' | '+' | '*') {
                out.push('.');
            }
            out.push(c);
        }
        out.push_str("$/");
        out
    }

    /// HTMLEditorRuleSet::regexToPattern(): `str_replace('.', '', trim($regex, '/^$'))`
    pub fn regex_to_pattern(regex: &str) -> String {
        regex.trim_matches(['/', '^', '$']).replace('.', "")
    }

    /// HTMLEditorRuleSet::__construct()
    pub fn new() -> HTMLEditorRuleSet {
        HTMLEditorRuleSet {
            global_rule: HTMLEditorElementRule::new(GLOBAL_NAME, false, false, false, false),
            element_rules: vec![],
            element_pattern_rules: vec![],
            element_substitution_rules: vec![],
        }
    }

    /// `getGlobalRule()`: the rule applied to every element.
    pub fn get_global_rule(&self) -> &HTMLEditorElementRule {
        &self.global_rule
    }

    /// The global rule, mutable.
    pub fn get_global_rule_mut(&mut self) -> &mut HTMLEditorElementRule {
        &mut self.global_rule
    }

    /// HTMLEditorRuleSet::getElementRules(): the named rules, then the pattern rules
    pub fn get_element_rules(&self) -> Vec<&HTMLEditorElementRule> {
        self.element_rules.iter().chain(self.element_pattern_rules.iter()).collect()
    }

    /// `getElementSubstitutionRules()`: (from, to) element names.
    pub fn get_element_substitution_rules(&self) -> &[(String, String)] {
        &self.element_substitution_rules
    }

    /// HTMLEditorRuleSet::addElementRule()
    pub fn add_element_rule(&mut self, rule: HTMLEditorElementRule) -> &mut Self {
        let name = rule.get_name().to_string();
        let list = if rule.get_name_is_pattern() { &mut self.element_pattern_rules } else { &mut self.element_rules };
        match list.iter_mut().find(|r| r.get_name() == name) {
            Some(r) => *r = rule,
            None => list.push(rule),
        }
        self.element_substitution_rules.retain(|(from, _)| *from != name);
        self
    }

    /// HTMLEditorRuleSet::addElementSubstitutionRule()
    pub fn add_element_substitution_rule(&mut self, from: &str, to: &str) -> Result<&mut Self, String> {
        if Self::name_is_pattern(from) || Self::name_is_pattern(to) {
            return Err("Cannot add element substitutions using patterns.".into());
        }
        match self.element_substitution_rules.iter_mut().find(|(f, _)| f == from) {
            Some(e) => e.1 = to.to_string(),
            None => self.element_substitution_rules.push((from.to_string(), to.to_string())),
        }
        self.element_rules.retain(|r| r.get_name() != from);
        Ok(self)
    }

    /// HTMLEditorRuleSet::removeElementRule()
    pub fn remove_element_rule(&mut self, rule_name: &str) -> &mut Self {
        self.element_pattern_rules.retain(|r| r.get_name() != rule_name);
        self.element_rules.retain(|r| r.get_name() != rule_name);
        self.element_substitution_rules.retain(|(f, _)| f != rule_name);
        self
    }

    /// HTMLEditorRuleSet::getRuleForElement()
    pub fn get_rule_for_element(&self, tag: &str) -> Option<&HTMLEditorElementRule> {
        if let Some(r) = self.element_rules.iter().find(|r| r.get_name() == tag) {
            return Some(r);
        }
        if let Some((_, to)) = self.element_substitution_rules.iter().find(|(f, _)| f == tag) {
            return self.get_rule_for_element(to);
        }
        self.element_pattern_rules.iter().find(|r| preg_match(r.get_name(), tag))
    }

    /// HTMLEditorRuleSet::isElementAllowed()
    pub fn is_element_allowed(&self, dom: &html5::dom::Dom, el: html5::dom::NodeId) -> bool {
        dom.tag_name(el).and_then(|t| self.get_rule_for_element(t)).is_some_and(|r| r.is_element_allowed(dom, el))
    }
}

/// preg_match() of a `/…/` regex built by patternToRegex()
pub fn preg_match(regex: &str, subject: &str) -> bool {
    let body = regex.strip_prefix('/').and_then(|r| r.strip_suffix('/')).unwrap_or(regex);
    regex::Regex::new(body).is_ok_and(|re| re.is_match(subject))
}

#[cfg(test)]
mod tests {
    use super::HTMLEditorRuleSet;

    #[test]
    fn patterns() {
        assert!(HTMLEditorRuleSet::name_is_pattern("data*"));
        assert_eq!(HTMLEditorRuleSet::pattern_to_regex("data*"), "/^data.*$/");
        assert_eq!(HTMLEditorRuleSet::regex_to_pattern("/^data.*$/"), "data*");
    }
}
