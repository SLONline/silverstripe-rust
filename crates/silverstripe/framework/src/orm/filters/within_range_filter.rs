//! `SilverStripe\ORM\Filters\WithinRangeFilter` – `field >= min AND field <= max` (see search_filter.rs).

use super::search_filter::{Filter, Kind};

pub const CLASS: &str = "SilverStripe\\ORM\\Filters\\WithinRangeFilter";

pub fn new(name: &str) -> Filter {
    Filter::named(Kind::WithinRange, name)
}
