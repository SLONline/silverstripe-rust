//! `SilverStripe\ORM\Filters\ExactMatchFilter` – `field = ?` / `IN (…)` (see search_filter.rs).

use super::search_filter::{Filter, Kind};

/// The `SilverStripe\ORM\Filters\ExactMatchFilter` class name.
pub const CLASS: &str = "SilverStripe\\ORM\\Filters\\ExactMatchFilter";

/// A exact match filter on the field `name`.
pub fn new(name: &str) -> Filter {
    Filter::named(Kind::ExactMatch, name)
}
