//! SilverStripe\Dev\Command\DbDefaults – `sake db:defaults` / `dev/build/defaults`

use super::dev_command::{DevCommand, Input, SUCCESS};
use crate::core::class_info::ClassInfo;
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::orm::db::DB;
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::{PolyOutput, LIST_UNORDERED};

/// `DbDefaults`: the `db:defaults` / `dev/build/defaults` command
pub struct DbDefaults;

impl PolyCommand for DbDefaults {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "CAN_DEV_BUILD"]
    }

    fn get_name(&self) -> String {
        "db:defaults".into()
    }

    fn get_description(&self) -> String {
        "Build the default data, calling requireDefaultRecords on all DataObject classes".into()
    }

    fn get_title(&self) -> String {
        "Defaults Builder".into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.dev_command_run(ds, input, output)
    }
}

impl DevCommand for DbDefaults {
    fn get_heading(&self, _ds: &DataStore) -> String {
        "Building default data for all DataObject classes".into()
    }

    fn execute(&self, ds: &DataStore, _input: &Input, output: &mut PolyOutput) -> i32 {
        // ClassInfo::subclassesFor(DataObject::class) without DataObject itself
        let data_classes = ClassInfo::subclasses_for(DATA_OBJECT, false);
        if output.is_quiet() {
            DB::quiet(true);
        }
        output.start_list(LIST_UNORDERED);
        for data_class in &data_classes {
            if DataObjectSchema::spec(data_class).is_some() {
                if let Err(e) = DataObject::require_default_records(ds, data_class) {
                    DB::alteration_message(&e.to_string(), "error");
                }
            }
            output.write_list_item(&[&format!("Defaults loaded for {data_class}")]);
        }
        output.stop_list();
        SUCCESS
    }
}
