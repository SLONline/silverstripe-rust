//! `SilverStripe\ORM\DataQueryManipulator` – changes the SQLSelect of a DataQuery when it is finalised
//! (DataQuery::getFinalisedQuery() calls the hooks before and after augmentSQL()).

use crate::orm::data_query::DataQuery;
use crate::orm::data_object::OrmError;
use crate::orm::queries::sql_select::SQLSelect;
use crate::orm::Stage;

/// `SilverStripe\ORM\DataQueryManipulator`: hooks called before and after augmentSQL() when a
/// DataQuery is finalised
pub trait DataQueryManipulator: std::fmt::Debug {
    /// beforeGetFinalisedQuery($dataQuery, $queriedColumns, $sqlSelect)
    fn before_get_finalised_query(&self, query_state: &DataQuery, stage: Stage, query: &mut SQLSelect) -> Result<(), OrmError>;

    /// afterGetFinalisedQuery($dataQuery, $queriedColumns, $sqlQuery)
    fn after_get_finalised_query(&self, query_state: &DataQuery, query: &mut SQLSelect);
}
