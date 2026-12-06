//! SilverStripe\Dev\Command\DbBuild – `sake db:build` / `dev/build`

use super::dev_command::{DevCommand, Input, SUCCESS};
use crate::cli::console::{InputOption, OptionMode};
use crate::poly_execution::poly_command::PolyCommand;
use crate::core::class_info::ClassInfo;
use crate::orm::connect::my_sql_schema_manager::MySQLSchemaManager;
use crate::orm::connect::table_builder::TableBuilder;
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::orm::db::DB;
use crate::orm::DataStore;
use crate::poly_execution::poly_output::{PolyOutput, LIST_UNORDERED};

/// DbBuild.classname_value_remapping (not configured in this project)
const CLASSNAME_VALUE_REMAPPING: &[(&str, &str)] = &[];

/// DbBuild.show_record_counts
const SHOW_RECORD_COUNTS: bool = true;

/// `DbBuild`: the `db:build` / `dev/build` command
pub struct DbBuild {
    /// the database did not exist and was created before the build (DB::is_active() was false)
    pub created_database: Option<String>,
}

impl DbBuild {
    /// DbBuild::doBuild()
    pub fn do_build(&self, ds: &DataStore, output: &mut PolyOutput, populate: bool) {
        if output.is_quiet() {
            DB::quiet(true);
        }
        // Set up the initial database
        if self.created_database.is_some() {
            output.writeln(&["<options=bold>Creating database</>", ""]);
        }
        // Build the database.  Most of the hard work is handled by DataObject
        let data_classes: Vec<String> = ClassInfo::subclasses_for(DATA_OBJECT, false);

        output.writeln(&["<options=bold>Creating database tables</>", ""]);
        output.start_list(LIST_UNORDERED);
        {
            let mut sm = MySQLSchemaManager::new(ds);
            TableBuilder::build_tables(ds, &mut sm, &data_classes, output.is_quiet(), SHOW_RECORD_COUNTS);
        }
        output.stop_list();

        if populate {
            output.writeln(&["<options=bold>Creating database records</>", ""]);
            output.start_list(LIST_UNORDERED);
            // Remap obsolete class names
            self.migrate_class_names(ds);
            // Require all default records
            for data_class in &data_classes {
                // Test_ indicates that it's the data class is part of testing system
                if !data_class.contains("Test_") && DataObjectSchema::spec(data_class).is_some() {
                    output.write_list_item(&[data_class]);
                    if let Err(e) = DataObject::require_default_records(ds, data_class) {
                        DB::alteration_message(&e.to_string(), "error");
                    }
                }
            }
            output.stop_list();
        }
        output.writeln(&["<options=bold>Database build completed!</>", ""]);
        for data_class in &data_classes {
            if DataObjectSchema::spec(data_class).is_some() {
                DataObject::on_after_build(ds, data_class);
            }
        }
        // extend('onAfterBuild'): DbBuildExtension (_config/extensions.yml), DbBuildSessionExtension (session.yml)
        crate::dev::validation::db_build_extension::DbBuildExtension::on_after_build();
        crate::control::session_handler::db_build_session_extension::DbBuildSessionExtension::on_after_build(ds, output);
    }

    /// migrateClassNames()
    fn migrate_class_names(&self, ds: &DataStore) {
        if CLASSNAME_VALUE_REMAPPING.is_empty() {
            // updateLegacyClassNameField() finds no invalid classes for an empty mapping
            return;
        }
        for class in ClassInfo::subclasses_for(DATA_OBJECT, false) {
            for (field, spec) in DataObjectSchema::database_fields_uninherited(&class) {
                let class_name = spec.split('(').next().unwrap_or("");
                if class_name.ends_with("DBClassName") || class_name == "ClassName" {
                    self.update_legacy_class_name_field(ds, &class, &field);
                }
            }
        }
    }

    /// updateLegacyClassNameField()
    fn update_legacy_class_name_field(&self, ds: &DataStore, class: &str, field: &str) {
        let table = DataObjectSchema::table_name(class);
        let Ok((rows, _)) = ds.query(&format!("SELECT DISTINCT(\"{field}\") FROM \"{table}\"")) else { return };
        let current: Vec<String> = rows.iter().filter_map(|r| r.first().and_then(|(_, v)| v.as_str().map(String::from))).collect();
        let invalid: Vec<&(&str, &str)> = CLASSNAME_VALUE_REMAPPING.iter().filter(|(k, _)| current.iter().any(|c| c == k)).collect();
        if invalid.is_empty() {
            return;
        }
        DB::alteration_message(&format!("Correcting obsolete {field} values for {} outdated types", invalid.len()), "obsolete");
        let esc = crate::orm::connect::my_sql_schema_manager::escape;
        let cases: Vec<String> = invalid
            .iter()
            .map(|(from, to)| format!("WHEN \"{field}\" = '{}' THEN '{}'", esc(from), esc(to)))
            .collect();
        let mut tables = vec![table.clone()];
        if DataObjectSchema::has_extension(class, "SilverStripe\\Versioned\\Versioned") {
            tables.push(format!("{table}_Live"));
            tables.push(format!("{table}_Versions"));
        }
        for t in tables {
            let _ = ds.query(&format!("UPDATE \"{t}\" SET \"{field}\" = CASE {} ELSE \"{field}\" END", cases.join(" ")));
        }
    }
}

impl PolyCommand for DbBuild {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "CAN_DEV_BUILD"]
    }

    fn get_name(&self) -> String {
        "db:build".into()
    }

    fn get_description(&self) -> String {
        "Build/rebuild this environment. Run this whenever you have updated your project sources".into()
    }

    fn get_title(&self) -> String {
        "Environment Builder".into()
    }

    /// getOptions()
    fn get_options(&self) -> Vec<InputOption> {
        vec![
            InputOption::new(
                "no-populate",
                None,
                OptionMode::None,
                "Don't run <info>requireDefaultRecords()</info> on the models when building.This will build the table but not insert any records",
            ),
            InputOption::new("dont_populate", None, OptionMode::None, "Deprecated - use <info>no-populate</info> instead"),
        ]
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.dev_command_run(ds, input, output)
    }
}

impl DevCommand for DbBuild {
    /// getHeading(): "Building database X using SilverStripe\ORM\Connect\MySQL 8.0.36"
    fn get_heading(&self, ds: &DataStore) -> String {
        let mut sm = MySQLSchemaManager::new(ds);
        let version = sm.get_version();
        // a database DbBuild creates itself is not selected yet when the heading is printed
        let name = if self.created_database.is_some() { String::new() } else { sm.get_selected_database() };
        format!("Building database {name} using SilverStripe\\ORM\\Connect\\MySQL {version}")
    }

    fn execute(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        // If this code is being run without a flush, we need to at least flush the class manifest
        if !input.get_option("flush") {
            // (a sake process builds its manifest once, on first use)
            let _ = crate::manifest::class_manifest::ClassManifest::inst();
        }
        let mut populate = !input.get_option("no-populate");
        if input.get_option("dont_populate") {
            populate = false;
        }
        self.do_build(ds, output, populate);
        SUCCESS
    }
}
