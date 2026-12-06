//! `SilverStripe\Dev\Constraint\SSListContainsOnlyMatchingItems` – every item of the list matches

use super::model_data_contains::ModelDataContains;
use super::{failure_message, first_match_to_string, FieldAccess, Match};

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Constraint\\SSListContainsOnlyMatchingItems";

#[derive(Clone, Debug)]
/// `SSListContainsOnlyMatchingItems`: the constraint that every item of a list matches one match
pub struct SSListContainsOnlyMatchingItems {
    r#match: Match,
    constraint: ModelDataContains,
}

impl SSListContainsOnlyMatchingItems {
    /// `__construct($match)`
    pub fn new(r#match: Match) -> SSListContainsOnlyMatchingItems {
        SSListContainsOnlyMatchingItems { constraint: ModelDataContains::new(r#match.clone()), r#match }
    }

    /// evaluate($other, '', true)
    pub fn matches<T: FieldAccess>(&self, other: &[T]) -> bool {
        other.iter().all(|item| self.constraint.matches(item))
    }

    /// evaluate($other, $description)
    pub fn evaluate<T: FieldAccess>(&self, other: &[T], other_export: &str, description: &str) -> Result<(), String> {
        if self.matches(other) {
            Ok(())
        } else {
            Err(failure_message(other_export, &self.to_string(), description))
        }
    }

    /// toString()
    pub fn to_string(&self) -> String {
        first_match_to_string(&self.r#match)
    }
}

#[cfg(test)]
mod tests {
    use super::super::ss_list_contains::SSListContains;
    use super::super::ss_list_contains_only::SSListContainsOnly;
    use super::*;
    use crate::php_serialize::PhpValue;

    fn item(pairs: &[(&str, PhpValue)]) -> Vec<(String, PhpValue)> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    /// the results and toString() of the PHP constraints for the same lists
    #[test]
    fn matches_php() {
        let list = vec![item(&[("Title", PhpValue::str("A")), ("Sort", PhpValue::Int(1))]), item(&[("Title", PhpValue::str("B")), ("Sort", PhpValue::Int(2))])];
        let m = |t: &str| vec![("Title".to_string(), PhpValue::str(t))];
        let mut c = SSListContains::new(vec![m("A"), m("C"), vec![("Sort".into(), PhpValue::str("2")), ("Title".into(), PhpValue::str("B"))]]);
        assert!(!c.matches(&list));
        assert_eq!(c.to_string(), " contains an item matching ( \"Title\" is \"C\")");
        let mut c = SSListContainsOnly::new(vec![m("A")]);
        assert!(!c.matches(&list));
        assert_eq!(c.to_string(), " contains an item matching ");
        let mut c = SSListContainsOnly::new(vec![m("B"), m("A"), m("X")]);
        assert!(!c.matches(&list));
        assert_eq!(c.to_string(), " contained only the given items, the following items were left over:\n( \"Title\" is \"X\")");
        let c = SSListContainsOnlyMatchingItems::new(vec![("Sort".into(), PhpValue::str("1"))]);
        assert!(!c.matches(&list));
        assert_eq!(c.to_string(), "contains only Objects where \"Sort\" is \"1\"");
        assert!(SSListContainsOnlyMatchingItems::new(vec![("Sort".into(), PhpValue::Bool(true))]).matches(&list));
    }
}
