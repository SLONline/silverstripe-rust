//! `SilverStripe\Dev\Constraint\SSListContainsOnly` – every item matches one of the matches and every
//! match is used

use super::ss_list_contains::SSListContains;
use super::{failure_message, FieldAccess, Match};

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Constraint\\SSListContainsOnly";

#[derive(Clone, Debug)]
/// `SSListContainsOnly`: the constraint that every item of a list matches one match and every match is used
pub struct SSListContainsOnly {
    /// the SSListContains state (the PHP parent class)
    pub inner: SSListContains,
    item_not_matching: bool,
}

impl SSListContainsOnly {
    /// `__construct($matches)`
    pub fn new(matches: Vec<Match>) -> SSListContainsOnly {
        SSListContainsOnly { inner: SSListContains::new(matches), item_not_matching: false }
    }

    /// evaluate($other, '', true)
    pub fn matches<T: FieldAccess>(&mut self, other: &[T]) -> bool {
        let mut success = true;
        for item in other {
            if !self.inner.check_if_item_evaluates_remaining_matches(item) {
                self.item_not_matching = true;
                success = false;
                break;
            }
        }
        //we have remaining matches?
        if !self.item_not_matching && !self.inner.matches.is_empty() {
            success = false;
            self.inner.has_leftover_items = true;
        }
        success
    }

    /// evaluate($other, $description)
    pub fn evaluate<T: FieldAccess>(&mut self, other: &[T], other_export: &str, description: &str) -> Result<(), String> {
        if self.matches(other) {
            Ok(())
        } else {
            Err(failure_message(other_export, &self.to_string(), description))
        }
    }

    /// getStubForToString()
    pub fn get_stub_for_to_string(&self) -> &'static str {
        if self.item_not_matching {
            SSListContains::STUB
        } else {
            " contained only the given items, the following items were left over:\n"
        }
    }

    /// toString()
    pub fn to_string(&self) -> String {
        self.inner.to_string_with(self.get_stub_for_to_string())
    }
}
