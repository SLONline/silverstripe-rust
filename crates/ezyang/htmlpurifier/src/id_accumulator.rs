//! `HTMLPurifier_IDAccumulator`: component of HTMLPurifier_AttrContext that accumulates IDs to prevent
//! dupes. Many of these accumulators can be created; the purifier only creates one per document.

use crate::config::Config;
use crate::context::Context;
use crate::php::{PArray, Value};

/// `HTMLPurifier_IDAccumulator`
#[derive(Clone, Debug, Default)]
pub struct IDAccumulator {
    /// Lookup table of IDs we've accumulated.
    pub ids: PArray<bool>,
}

impl IDAccumulator {
    /// Builds an IDAccumulator, also initializing the default blacklist
    pub fn build(config: &Config, _context: &Context) -> IDAccumulator {
        let mut a = IDAccumulator::default();
        a.load(&config.get("Attr.IDBlacklist"));
        a
    }
    /// Add an ID to the lookup table. Returns true if the ID was unique and was added.
    pub fn add(&mut self, id: &str) -> bool {
        if self.ids.isset(id) {
            return false;
        }
        self.ids.set(id, true);
        true
    }
    /// Load a list of IDs into the lookup table
    pub fn load(&mut self, array_of_ids: &Value) {
        if let Value::Arr(a) = array_of_ids {
            for id in a.values() {
                self.ids.set(id.to_php_string().as_str(), true);
            }
        }
    }
}
