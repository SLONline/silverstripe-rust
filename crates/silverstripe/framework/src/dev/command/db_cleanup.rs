//! SilverStripe\Dev\Command\DbCleanup – `sake db:cleanup` / `dev/build/cleanup`: deletes the rows of
//! subclass tables whose record in the base table belongs to another class

use std::collections::HashSet;

use super::dev_command::{DevCommand, Input, SUCCESS};
use crate::core::class_info::ClassInfo;
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::{PolyOutput, LIST_UNORDERED};

/// `DbCleanup`: the `db:cleanup` / `dev/build/cleanup` command
pub struct DbCleanup;

impl PolyCommand for DbCleanup {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "CAN_DEV_BUILD"]
    }

    fn get_name(&self) -> String {
        "db:cleanup".into()
    }

    fn get_description(&self) -> String {
        "Remove records that don't have corresponding rows in their parent class tables".into()
    }

    fn get_title(&self) -> String {
        "Database Cleanup".into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.dev_command_run(ds, input, output)
    }
}

/// is_subclass_of($class, $parent)
fn is_subclass_of(class: &str, parent: &str) -> bool {
    class != parent && DataObjectSchema::ancestry(class).iter().any(|a| a == parent)
}

impl DevCommand for DbCleanup {
    fn get_heading(&self, _ds: &DataStore) -> String {
        "Deleting records with no corresponding row in their parent class tables".into()
    }

    fn execute(&self, ds: &DataStore, _input: &Input, output: &mut PolyOutput) -> i32 {
        let mut base_classes = vec![];
        for class in ClassInfo::subclasses_for(DATA_OBJECT, true) {
            if DataObjectSchema::spec(&class).map(|s| s.parent == DATA_OBJECT).unwrap_or(false) {
                base_classes.push(class);
            }
        }
        let mut count_deleted = 0;
        output.start_list(LIST_UNORDERED);
        for base_class in &base_classes {
            let base_table = DataObjectSchema::base_data_table(base_class);
            let subclasses: Vec<String> = DataObjectSchema::subclasses_for(base_class)
                .into_iter()
                .skip(1)
                .filter(|s| DataObjectSchema::class_has_table(s))
                .collect();
            if subclasses.is_empty() {
                continue;
            }
            let records = ds.query(&format!("SELECT * FROM \"{base_table}\"")).map(|r| r.0).unwrap_or_default();
            let mut record_exists: Vec<HashSet<String>> = vec![];
            for subclass in &subclasses {
                let table = DataObjectSchema::table_name(subclass);
                let ids = ds.query(&format!("SELECT \"ID\" FROM \"{table}\"")).map(|r| r.0).unwrap_or_default();
                record_exists.push(ids.iter().filter_map(|row| row.first().map(|(_, v)| v.to_php_string())).collect());
            }
            for record in &records {
                let field = |k: &str| record.iter().find(|(n, _)| n == k).map(|(_, v)| v.to_php_string()).unwrap_or_default();
                let (id, class_name) = (field("ID"), field("ClassName"));
                for (k, subclass) in subclasses.iter().enumerate() {
                    if class_name != *subclass && !is_subclass_of(&class_name, subclass) && record_exists[k].contains(&id) {
                        let table = DataObjectSchema::table_name(subclass);
                        let sql = format!("DELETE FROM \"{table}\" WHERE \"ID\" = ?");
                        output.write_list_item(&[&format!("{sql} [{id}]")]);
                        let _ = ds.prepared_exec(&sql, &[PhpValue::Int(id.parse().unwrap_or(0))]);
                        count_deleted += 1;
                    }
                }
            }
        }
        output.stop_list();
        output.writeln(&[&format!("Deleted {count_deleted} rows")]);
        SUCCESS
    }
}
