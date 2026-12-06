//! SilverStripe\ORM\Connect\MySQLQueryBuilder: MySQL's LIMIT without a row count

use super::db_query_builder::DBQueryBuilder;

/// MySQLQueryBuilder::MAX_ROWS
pub const MAX_ROWS: &str = "18446744073709551615";

/// `SilverStripe\ORM\Connect\MySQLQueryBuilder`: DBQueryBuilder with MySQL's LIMIT.
pub struct MySQLQueryBuilder;

impl MySQLQueryBuilder {
    /// buildLimitFragment() for `['limit' => $limit, 'start' => $start]`; a null limit means MAX_ROWS
    pub fn build_limit_fragment(limit: Option<i64>, start: Option<i64>) -> String {
        let nl = DBQueryBuilder::get_separator();
        let limit = limit.map(|l| l.to_string()).unwrap_or_else(|| MAX_ROWS.to_string());
        let mut clause = format!("{nl}LIMIT {limit}");
        if let Some(s) = start.filter(|s| *s != 0) {
            clause.push_str(&format!(" OFFSET {s}"));
        }
        clause
    }
}
