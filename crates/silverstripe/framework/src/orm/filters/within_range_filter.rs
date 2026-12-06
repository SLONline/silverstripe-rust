//! `SilverStripe\ORM\Filters\WithinRangeFilter` – `field >= min AND field <= max` (see search_filter.rs).

use super::search_filter::{Filter, Kind};

/// The `SilverStripe\ORM\Filters\WithinRangeFilter` class name.
pub const CLASS: &str = "SilverStripe\\ORM\\Filters\\WithinRangeFilter";

/// A within range filter on the field `name`.
pub fn new(name: &str) -> Filter {
    Filter::named(Kind::WithinRange, name)
}
