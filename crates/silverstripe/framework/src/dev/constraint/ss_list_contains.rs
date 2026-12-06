//! `SilverStripe\Dev\Constraint\SSListContains` – every match is matched by a different item of the list

use super::model_data_contains::ModelDataContains;
use super::{failure_message, FieldAccess, Match};
use crate::php_serialize::PhpValue;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Constraint\\SSListContains";

#[derive(Clone, Debug)]
/// `SSListContains`: the constraint that each match is matched by a different item of a list
pub struct SSListContains {
    /// the matches not yet matched by an item
    pub matches: Vec<Match>,
    /// `$hasLeftoverItems`: some matches were not matched by an item
    pub has_leftover_items: bool,
}

impl SSListContains {
    /// `__construct($matches)`
    pub fn new(matches: Vec<Match>) -> SSListContains {
        SSListContains { matches, has_leftover_items: false }
    }

    /// evaluate($other, '', true)
    pub fn matches<T: FieldAccess>(&mut self, other: &[T]) -> bool {
        for item in other {
            self.check_if_item_evaluates_remaining_matches(item);
        }
        //we have remaining matches?
        if !self.matches.is_empty() {
            self.has_leftover_items = true;
            return false;
        }
        true
    }

    /// evaluate($other, $description)
    pub fn evaluate<T: FieldAccess>(&mut self, other: &[T], other_export: &str, description: &str) -> Result<(), String> {
        if self.matches(other) {
            Ok(())
        } else {
            Err(failure_message(other_export, &self.to_string(), description))
        }
    }

    /// checkIfItemEvaluatesRemainingMatches(): removes the first match the item matches
    pub fn check_if_item_evaluates_remaining_matches<T: FieldAccess + ?Sized>(&mut self, item: &T) -> bool {
        match self.matches.iter().position(|m| ModelDataContains::new(m.clone()).matches(item)) {
            Some(i) => {
                self.matches.remove(i);
                true
            }
            None => false,
        }
    }

    /// toString() with the given stub
    pub fn to_string_with(&self, stub: &str) -> String {
        let all = self
            .matches
            .iter()
            .map(|m| {
                let parts: Vec<String> = m.iter().map(|(k, v): &(String, PhpValue)| format!(" \"{k}\" is \"{}\"", v.to_php_string())).collect();
                format!("({})", parts.join(" and "))
            })
            .collect::<Vec<_>>()
            .join("\n or ");
        format!("{stub}{all}")
    }

    /// toString()
    pub fn to_string(&self) -> String {
        self.to_string_with(Self::STUB)
    }

    /// getStubForToString()
    pub const STUB: &'static str = " contains an item matching ";
}
