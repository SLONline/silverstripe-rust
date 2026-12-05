//! `SilverStripe\ORM\Filters\ExactMatchFilter` – `field = ?` / `IN (…)` (see search_filter.rs).

use super::search_filter::{Filter, Kind};

pub const CLASS: &str = "SilverStripe\\ORM\\Filters\\ExactMatchFilter";

pub fn new(name: &str) -> Filter {
    Filter::named(Kind::ExactMatch, name)
}
