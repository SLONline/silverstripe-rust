//! `SilverStripe\ORM\Filters\PartialMatchFilter` (and StartsWithFilter / EndsWithFilter) – `LIKE '%value%'`
//! (see search_filter.rs).

use super::search_filter::{Filter, Kind};

pub const CLASS: &str = "SilverStripe\\ORM\\Filters\\PartialMatchFilter";

pub fn new(name: &str) -> Filter {
    Filter::named(Kind::PartialMatch, name)
}
