//! `SilverStripe\Dev\Validation\RelationValidationService` – checks that the relations of the DataObject
//! classes are set up in both directions (has_one ↔ has_many / belongs_to, many_many ↔ belongs_many_many),
//! from each class's own (uninherited) config. Opt-in: `output_enabled` lists the issues after dev/build.

use std::cell::RefCell;

use ::config::value::{ConfigValue, Key};

use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;
use crate::orm::db::DB;

/// The PHP class name
pub const RELATION_VALIDATION_SERVICE: &str = "SilverStripe\\Dev\\Validation\\RelationValidationService";
const DATA_OBJECT: &str = "SilverStripe\\ORM\\DataObject";
/// DataObjectSchema::HAS_ONE_MULTI_RELATIONAL
const HAS_ONE_MULTI_RELATIONAL: &str = "multirelational";

#[derive(Default)]
/// `RelationValidationService`: the settings of a validation run and the issues it found
pub struct RelationValidationService {
    /// Ignore any configuration, useful for debugging specific classes
    pub ignore_config: bool,
    errors: Vec<String>,
}

thread_local! {
    static SINGLETON: RefCell<RelationValidationService> = RefCell::new(RelationValidationService::default());
}

/// `is_subclass_of($class, $parent)` over the class manifest
fn is_subclass_of(class: &str, parent: &str) -> bool {
    let anc = ClassInfo::ancestry(class);
    anc.len() > 1 && anc[..anc.len() - 1].iter().any(|(l, _)| *l == parent.to_lowercase())
}

fn key_string(k: &Key) -> String {
    match k {
        Key::Int(i) => i.to_string(),
        Key::Str(s) => s.clone(),
    }
}

/// `(array) $value`
fn to_array(v: Option<ConfigValue>) -> Vec<(String, ConfigValue)> {
    match v {
        None | Some(ConfigValue::Null) => vec![],
        Some(ConfigValue::Array(a)) => a.iter().map(|(k, v)| (key_string(k), v.clone())).collect(),
        Some(v) => vec![("0".into(), v)],
    }
}

/// `DataObject::singleton($class)->config()->uninherited($name)` as an array
fn uninherited(class: &str, name: &str) -> Vec<(String, ConfigValue)> {
    to_array(Config::for_class(&ClassInfo::class_name(class)).uninherited(name))
}

/// parsePlainRelation(): `Class.relation` as (class, relation)
fn parse_plain_relation(relation_data: &str) -> Option<(String, String)> {
    if !relation_data.contains('.') {
        return None;
    }
    let segments: Vec<&str> = relation_data.split('.').collect();
    if segments.len() != 2 {
        return None;
    }
    Some((segments[0].to_string(), segments[1].to_string()))
}

/// parseManyManyRelation(): the related class (of the `to` has_one of a `through` relation)
fn parse_many_many_relation(relation_data: &ConfigValue) -> Option<String> {
    let ConfigValue::Array(a) = relation_data else { return Some(relation_data.to_php_string()) };
    let get = |k: &str| a.get(&Key::Str(k.into()));
    let (Some(through), Some(to)) = (get("through"), get("to")) else { return None };
    let through = through.to_php_string();
    if !is_subclass_of(&through, DATA_OBJECT) {
        return None;
    }
    let to = to.to_php_string();
    let spec = uninherited(&through, "has_one").into_iter().find(|(k, _)| *k == to).map(|(_, v)| v)?;
    match spec {
        ConfigValue::Array(s) => s.get(&Key::Str("class".into())).filter(|v| !v.is_null()).map(ConfigValue::to_php_string),
        v => Some(v.to_php_string()),
    }
}

impl RelationValidationService {
    /// singleton(): the service of this thread
    pub fn with_singleton<R>(f: impl FnOnce(&mut RelationValidationService) -> R) -> R {
        SINGLETON.with(|s| f(&mut s.borrow_mut()))
    }

    /// clearErrors(): forgets the issues found
    pub fn clear_errors(&mut self) {
        self.errors.clear();
    }

    /// reset()
    pub fn reset(&mut self) {
        self.clear_errors();
        self.ignore_config = false;
    }

    /// validateRelations(): every DataObject class the configuration does not ignore
    pub fn validate_relations(&mut self) -> Vec<String> {
        self.reset();
        let classes = ClassInfo::subclasses_for(DATA_OBJECT, true);
        self.validate_classes(&classes)
    }

    /// executeValidation(): the issues as error alteration messages
    pub fn execute_validation(&mut self) {
        let errors = self.validate_relations();
        if errors.is_empty() {
            return;
        }
        DB::alteration_message(&format!("{} : {} issues found (listed below)", ClassInfo::short_name(RELATION_VALIDATION_SERVICE), errors.len()), "error");
        for message in &errors {
            DB::alteration_message(message, "error");
        }
    }

    /// inspectClasses(): the given classes, ignoring any configuration
    pub fn inspect_classes(&mut self, classes: &[String]) -> Vec<String> {
        self.reset();
        self.ignore_config = true;
        self.validate_classes(classes)
    }

    /// isIgnored(): allow rules, deny rules, then deny relations
    pub fn is_ignored(&self, class: &str, relation: Option<&str>) -> bool {
        if self.ignore_config {
            return false;
        }
        if !self.match_rules(class, "allow_rules") {
            return true;
        }
        if self.match_rules(class, "deny_rules") {
            return true;
        }
        let Some(relation) = relation else { return false };
        for (_, relation_data) in to_array(Config::for_class(RELATION_VALIDATION_SERVICE).get("deny_relations", ::config::collections::config_collection_interface::Exclude::NONE)) {
            if relation_data.is_null() {
                continue;
            }
            let Some((c, r)) = parse_plain_relation(&relation_data.to_php_string()) else { continue };
            if class == c && relation == r {
                return true;
            }
        }
        false
    }

    /// matchRules(): the class has a prefix of the rules ('' = a class without namespace)
    fn match_rules(&self, class: &str, rule: &str) -> bool {
        for (_, pattern) in to_array(Config::for_class(RELATION_VALIDATION_SERVICE).get(rule, ::config::collections::config_collection_interface::Exclude::NONE)) {
            if pattern.is_null() {
                continue;
            }
            let pattern = pattern.to_php_string();
            if pattern.is_empty() {
                if class == ClassInfo::short_name(class) {
                    return true;
                }
                continue;
            }
            if class.starts_with(&pattern) {
                return true;
            }
        }
        false
    }

    fn validate_classes(&mut self, classes: &[String]) -> Vec<String> {
        for class in classes {
            if class == DATA_OBJECT {
                continue;
            }
            if self.is_ignored(class, None) {
                continue;
            }
            self.validate_class(class);
        }
        self.errors.clone()
    }

    fn validate_class(&mut self, class: &str) {
        if !is_subclass_of(class, DATA_OBJECT) {
            self.log_error(class, "", "Inspected class is not a DataObject.");
            return;
        }
        self.validate_has_one(class);
        self.validate_belongs_to(class);
        self.validate_has_many(class);
        self.validate_many_many(class);
        self.validate_belongs_many_many(class);
    }

    /// Counts the `{$class}.{$relation_name}` back relations among the given relations
    fn count_back_relations(relations: &[(String, ConfigValue)], class: &str, relation_name: &str) -> usize {
        relations
            .iter()
            .filter_map(|(_, v)| parse_plain_relation(&v.to_php_string()))
            .filter(|(c, r)| c == class && r == relation_name)
            .count()
    }

    fn validate_has_one(&mut self, class: &str) {
        for (relation_name, relation_data) in uninherited(class, "has_one") {
            let relation_data = match relation_data {
                ConfigValue::Array(spec) => {
                    let Some(c) = spec.get(&Key::Str("class".into())).filter(|v| !v.is_null()) else {
                        self.log_error(class, &relation_name, "No class has been defined for this relation.");
                        continue;
                    };
                    let c = c.to_php_string();
                    if matches!(spec.get(&Key::Str(HAS_ONE_MULTI_RELATIONAL.into())), Some(ConfigValue::Bool(true))) && c != DATA_OBJECT {
                        self.log_error(class, &relation_name, "has_one relation that can handle multiple reciprocal has_many relations must be polymorphic.");
                        continue;
                    }
                    c
                }
                v => v.to_php_string(),
            };
            if self.is_ignored(class, Some(&relation_name)) {
                continue;
            }
            if relation_data.contains('.') {
                self.log_error(class, &relation_name, &format!("Relation {relation_data} is not in the expected format (needs class only format)."));
                return;
            }
            // Skip checking for back relations when has_one is polymorphic
            if relation_data == DATA_OBJECT {
                continue;
            }
            if !is_subclass_of(&relation_data, DATA_OBJECT) {
                self.log_error(class, &relation_name, &format!("Related class {relation_data} is not a DataObject."));
                return;
            }
            // Try to find the back relation - it can be either in belongs_to or has_many
            let found = Self::count_back_relations(&uninherited(&relation_data, "has_many"), class, &relation_name)
                + Self::count_back_relations(&uninherited(&relation_data, "belongs_to"), class, &relation_name);
            if found == 0 {
                self.log_error(class, &relation_name, "Back relation not found or ambiguous (needs class.relation format)");
            } else if found > 1 {
                self.log_error(class, &relation_name, "Back relation is ambiguous");
            }
        }
    }

    /// belongs_to / has_many / belongs_many_many: `Class.relation` whose class has the `relation` in
    /// `back_config`
    fn validate_plain_relations(&mut self, class: &str, config: &str, back_config: &str, not_found: &str) {
        for (relation_name, relation_data) in uninherited(class, config) {
            if self.is_ignored(class, Some(&relation_name)) {
                continue;
            }
            let Some((related_class, related_relation)) = parse_plain_relation(&relation_data.to_php_string()) else {
                self.log_error(class, &relation_name, "Relation is not in the expected format (needs class.relation format)");
                continue;
            };
            if !is_subclass_of(&related_class, DATA_OBJECT) {
                self.log_error(class, &relation_name, &format!("Related class {related_class} is not a DataObject."));
                continue;
            }
            if uninherited(&related_class, back_config).iter().any(|(k, _)| *k == related_relation) {
                continue;
            }
            self.log_error(class, &relation_name, not_found);
        }
    }

    fn validate_belongs_to(&mut self, class: &str) {
        self.validate_plain_relations(class, "belongs_to", "has_one", "Back relation not found");
    }

    fn validate_has_many(&mut self, class: &str) {
        self.validate_plain_relations(class, "has_many", "has_one", "Back relation not found or ambiguous (needs class.relation format)");
    }

    fn validate_many_many(&mut self, class: &str) {
        for (relation_name, relation_data) in uninherited(class, "many_many") {
            if self.is_ignored(class, Some(&relation_name)) {
                continue;
            }
            let related_class = parse_many_many_relation(&relation_data).unwrap_or_default();
            if !is_subclass_of(&related_class, DATA_OBJECT) {
                self.log_error(class, &relation_name, &format!("Related class {related_class} is not a DataObject."));
                continue;
            }
            let found = Self::count_back_relations(&uninherited(&related_class, "belongs_many_many"), class, &relation_name);
            if found == 0 {
                self.log_error(class, &relation_name, "Back relation not found or ambiguous (needs class.relation format)");
            } else if found > 1 {
                self.log_error(class, &relation_name, "Back relation is ambiguous");
            }
        }
    }

    fn validate_belongs_many_many(&mut self, class: &str) {
        self.validate_plain_relations(class, "belongs_many_many", "many_many", "Back relation not found");
    }

    /// logError(): `Class / relation : message` (a falsy relation: `Class : message`)
    fn log_error(&mut self, class: &str, relation: &str, message: &str) {
        let prefix = if relation.is_empty() || relation == "0" { class.to_string() } else { format!("{class} / {relation}") };
        self.errors.push(format!("{prefix} : {message}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_relation_needs_exactly_one_dot() {
        assert_eq!(parse_plain_relation("A\\B.Rel"), Some(("A\\B".into(), "Rel".into())));
        assert_eq!(parse_plain_relation("A\\B"), None);
        assert_eq!(parse_plain_relation("A.B.C"), None);
    }

    #[test]
    fn falsy_relation_is_left_out_of_the_message() {
        let mut s = RelationValidationService::default();
        s.log_error("A", "0", "m");
        s.log_error("A", "R", "m");
        assert_eq!(s.errors, vec!["A : m".to_string(), "A / R : m".to_string()]);
    }
}
