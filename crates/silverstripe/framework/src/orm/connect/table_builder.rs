//! SilverStripe\ORM\Connect\TableBuilder

use super::db_schema_manager::{schema_update, DBSchemaManager};
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::db::{echo, DB};
use crate::orm::DataStore;

/// `SilverStripe\ORM\Connect\TableBuilder`: builds the tables of the DataObject classes.
pub struct TableBuilder;

impl TableBuilder {
    /// TableBuilder::buildTables()
    pub fn build_tables(
        ds: &DataStore,
        db_schema: &mut dyn DBSchemaManager,
        data_classes: &[String],
        quiet: bool,
        show_record_counts: bool,
    ) {
        schema_update(db_schema, &mut |sm: &mut dyn DBSchemaManager| {
            for data_class in data_classes {
                // Check if class exists before trying to instantiate
                if DataObjectSchema::spec(data_class).is_none() {
                    continue;
                }
                if !quiet {
                    let table_name = DataObjectSchema::table_name(data_class);
                    let count_suffix = if show_record_counts && sm.has_table(&table_name) {
                        match ds.query(&format!("SELECT COUNT(*) FROM \"{table_name}\"")) {
                            Ok((rows, _)) => {
                                let v = rows.first().and_then(|r| r.first()).and_then(|(_, v)| v.as_int()).unwrap_or(0);
                                format!(" ({v} records)")
                            }
                            Err(_) => " (error getting record count)".to_string(),
                        }
                    } else {
                        String::new()
                    };
                    if DB::is_cli() {
                        echo(&format!(" * {table_name}{count_suffix}\n"));
                    } else {
                        echo(&format!("<li>{table_name}{count_suffix}</li>\n"));
                    }
                }
                // Instruct the class to apply its schema to the database
                DataObject::require_table(ds, data_class, sm);
            }
        });
    }
}
