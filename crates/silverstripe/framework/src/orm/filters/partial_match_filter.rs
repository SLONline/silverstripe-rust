//! `SilverStripe\ORM\Filters\PartialMatchFilter` (and StartsWithFilter / EndsWithFilter) – `LIKE '%value%'`
//! (see search_filter.rs).

use super::search_filter::{Filter, Kind};

/// The `SilverStripe\ORM\Filters\PartialMatchFilter` class name.
pub const CLASS: &str = "SilverStripe\\ORM\\Filters\\PartialMatchFilter";

/// A partial match filter on the field `name`.
pub fn new(name: &str) -> Filter {
    Filter::named(Kind::PartialMatch, name)
}
