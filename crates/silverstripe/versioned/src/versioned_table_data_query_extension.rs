//! `SilverStripe\Versioned\VersionedTableDataQueryExtension`: the tables DataQuery joins for a relation
//! (applyRelation(): has_one / has_many / many_many joins) are the stage tables of the current reading stage.

use framework::orm::DataStore;

/// `VersionedTableDataQueryExtension` (Extension of DataQuery).
pub struct VersionedTableDataQueryExtension;

impl VersionedTableDataQueryExtension {
    /// updateJoinTableName($class, $table, &$updated): the stage table of a staged versioned class, else None
    /// (the table stays)
    pub fn update_join_table_name(ds: &DataStore, class: &str, table: &str) -> Option<String> {
        let versioned = crate::versioned::versioned_of(class)?;
        if !versioned.has_stages() {
            return None;
        }
        let stage = ds.get_stage();
        Some(framework::orm::data_object::Extension::stage_table(versioned, table, stage).unwrap_or_else(|| table.to_string()))
    }

    /// DataQuery::getJoinTableName(): the table after the extension
    pub fn get_join_table_name(ds: &DataStore, class: &str, table: &str) -> String {
        Self::update_join_table_name(ds, class, table).unwrap_or_else(|| table.to_string())
    }
}
