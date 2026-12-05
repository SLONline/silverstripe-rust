//! `SilverStripe\Dev\Constraint\ModelDataContains` – every field of the match equals (`==`) the item's

use super::{failure_message, first_match_to_string, FieldAccess, Match};

pub const CLASS: &str = "SilverStripe\\Dev\\Constraint\\ModelDataContains";

#[derive(Clone, Debug)]
pub struct ModelDataContains {
    pub(crate) r#match: Match,
}

impl ModelDataContains {
    pub fn new(r#match: Match) -> ModelDataContains {
        ModelDataContains { r#match }
    }

    /// evaluate($other, '', true)
    pub fn matches<T: FieldAccess + ?Sized>(&self, other: &T) -> bool {
        self.r#match.iter().all(|(field_name, value)| other.field_value(field_name).loose_eq(value))
    }

    /// evaluate($other, $description): Err with the failure message
    pub fn evaluate<T: FieldAccess + ?Sized>(&self, other: &T, other_export: &str, description: &str) -> Result<(), String> {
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
