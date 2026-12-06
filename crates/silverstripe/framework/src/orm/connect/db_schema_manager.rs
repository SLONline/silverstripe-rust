//! SilverStripe\ORM\Connect\DBSchemaManager – the database independent part of building the schema:
//! a schema update collects table / field / index changes (`trans*`) while DataObject::requireTable()
//! runs, then applies them per table. The abstract methods are the trait's required methods
//! (MySQLSchemaManager implements them).

use std::cell::{Cell, RefCell};
use std::sync::LazyLock;

use regex::Regex;

use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::db::DB;
use crate::php_serialize::PhpValue;

/// DBSchemaManager::class
pub const DB_SCHEMA_MANAGER: &str = "SilverStripe\\ORM\\Connect\\DBSchemaManager";

thread_local! {
    /// protected static $table_name_warnings: table => class
    static TABLE_NAME_WARNINGS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// `static $table_name_info_sent` of requireTable()
    static TABLE_NAME_INFO_SENT: Cell<bool> = const { Cell::new(false) };
}

/// `/(?<type>\w+)\s*\(/`
static INDEX_TYPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?P<type>\w+)\s*\(").unwrap());

/// DBSchemaManager::showTableNameWarning($table, $class): a namespaced class without table_name
pub fn show_table_name_warning(table: &str, class: &str) {
    TABLE_NAME_WARNINGS.with(|w| {
        let mut w = w.borrow_mut();
        match w.iter_mut().find(|(t, _)| t == table) {
            Some(slot) => slot.1 = class.into(),
            None => w.push((table.into(), class.into())),
        }
    });
}

/// the class of `static::$table_name_warnings[$table]`
fn table_name_warning(table: &str) -> Option<String> {
    TABLE_NAME_WARNINGS.with(|w| w.borrow().iter().find(|(t, _)| t == table).map(|(_, c)| c.clone()))
}

/// canCheckAndRepairTable($tableName): check_and_repair_on_build, unless the table's model is (a
/// subclass of) one of exclude_models_from_db_checks
fn can_check_and_repair_table(class: &str, table_name: &str) -> bool {
    let config = Config::for_class(class);
    if !config.get_bool("check_and_repair_on_build") {
        return false;
    }
    let ignore_models = config.get_strings("exclude_models_from_db_checks");
    if !ignore_models.is_empty() {
        let model_for_table = ClassInfo::class_name(&DataObjectSchema::table_class(table_name).unwrap_or_default());
        for ignore_model in ignore_models {
            if ClassInfo::data_classes_for(&ignore_model).iter().any(|c| c.eq_ignore_ascii_case(&model_for_table)) {
                return false;
            }
        }
    }
    true
}

/// `$spec['parts']` of an array field spec (DBField::getFieldSpec())
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    /// `datatype`: the column type (e.g. `varchar`, `int`).
    pub datatype: String,
    /// `precision`: the length / precision, e.g. `255` or `9,2`.
    pub precision: Option<String>,
    /// `isset($values['default'])`: None when the default is null
    pub default: Option<PhpValue>,
    /// `enums`: the values of an enum / set column.
    pub enums: Vec<String>,
    /// `name`: the type name of the field (the DBField class's spec name).
    pub name: String,
}

/// A field spec as DBField::getFieldSpec() returns it: a db specific string or `['type', 'parts']`
#[derive(Clone, Debug, PartialEq)]
pub enum FieldSpec {
    /// A database specific spec string.
    Str(String),
    /// An array spec: `['type' => …, 'parts' => […]]`.
    Arr {
        /// `$spec['type']`: the name of the schema manager method that renders the parts.
        ty: String,
        /// `$spec['parts']`
        parts: Parts,
        /// `$spec['generated']`: (expression, STORED|VIRTUAL)
        generated: Option<(String, String)>,
    },
}

/// An index spec in the standard array format (`['type' => …, 'columns' => […]]`)
#[derive(Clone, Debug, PartialEq)]
pub struct IndexSpec {
    /// `type`: index, unique or fulltext.
    pub ty: String,
    /// `columns`: the indexed columns, in order.
    pub columns: Vec<String>,
}

/// One entry of `$indexSchema`: a spec, or `false` (dontRequireIndex)
#[derive(Clone, Debug, PartialEq)]
pub enum IndexReq {
    /// An index to require.
    Spec(IndexSpec),
    /// `false`: the index is not required (dontRequireIndex).
    False,
}

/// `$alteredIndexes[$index]`: a new spec or `['drop' => true]`
#[derive(Clone, Debug, PartialEq)]
pub enum AlteredIndex {
    /// The new index spec.
    Spec(IndexSpec),
    /// `['drop' => true]`: drop the index.
    Drop,
}

/// `$this->schemaUpdateTransaction[$table]`
#[derive(Clone, Debug, Default)]
pub struct TableChanges {
    /// create | alter
    pub command: String,
    /// `newFields`: field => spec of fields to create
    pub new_fields: Vec<(String, String)>,
    /// `newIndexes`: index => spec of indexes to create
    pub new_indexes: Vec<(String, IndexSpec)>,
    /// `alteredFields`: field => spec of fields to alter
    pub altered_fields: Vec<(String, String)>,
    /// `alteredIndexes`: index => spec of indexes to alter or drop
    pub altered_indexes: Vec<(String, AlteredIndex)>,
    /// `alteredOptions` / `options`: the MySQLDatabase entry (`ENGINE=…`)
    pub options: Option<String>,
    /// advancedOptions['rebuildCols']
    pub rebuild_cols: Vec<String>,
}

/// The state DBSchemaManager keeps between calls
#[derive(Default)]
pub struct SchemaState {
    /// lowercase table => table
    pub table_list: Vec<(String, String)>,
    /// `$schemaIsUpdating`: a schema update (schemaUpdate()) is running
    pub schema_is_updating: bool,
    /// `$schemaUpdateTransaction`: table => collected changes; None outside a schema update
    pub transaction: Option<Vec<(String, TableChanges)>>,
    /// protected $supressOutput
    pub supress_output: bool,
}

impl SchemaState {
    fn has_table(&self, table: &str) -> bool {
        let l = table.to_lowercase();
        self.table_list.iter().any(|(k, _)| *k == l)
    }

    fn trans(&mut self) -> &mut Vec<(String, TableChanges)> {
        self.transaction.get_or_insert_with(Vec::new)
    }

    fn table_changes(&mut self, table: &str) -> Option<&mut TableChanges> {
        self.trans().iter_mut().find(|(t, _)| t == table).map(|(_, c)| c)
    }

    /// transInitTable()
    fn init_table(&mut self, table: &str) -> &mut TableChanges {
        if self.table_changes(table).is_none() {
            self.trans().push((table.to_string(), TableChanges { command: "alter".into(), ..Default::default() }));
        }
        self.table_changes(table).unwrap()
    }
}

/// The result rows of a query
pub type Rows = Vec<Vec<(String, PhpValue)>>;

/// `$row[$name]` of a result row, or null when the column is missing.
pub fn col<'a>(row: &'a [(String, PhpValue)], name: &str) -> &'a PhpValue {
    static NULL: PhpValue = PhpValue::Null;
    row.iter().find(|(k, _)| k == name).map(|(_, v)| v).unwrap_or(&NULL)
}

/// `SilverStripe\ORM\Connect\DBSchemaManager`: the PHP abstract methods are the required methods (implemented by `MySQLSchemaManager`).
pub trait DBSchemaManager {
    /// The state the schema manager keeps between calls (`SchemaState`).
    fn state(&mut self) -> &mut SchemaState;

    /// static::class (the class its config is read from)
    fn class(&self) -> &'static str {
        DB_SCHEMA_MANAGER
    }

    /// `$this->supressOutput`
    fn supress_output(&self) -> bool {
        false
    }

    // ---- database access
    /// `$this->database->query($sql)`: the result rows.
    fn query(&mut self, sql: &str) -> Rows;
    /// `$this->database->preparedQuery($sql, $parameters)`: the number of affected rows.
    fn prepared_query(&mut self, sql: &str, params: &[PhpValue]) -> u64;
    /// Database::quoteString()
    fn quote_string(&self, s: &str) -> String;
    /// Database::supportsCollations()
    fn supports_collations(&self) -> bool {
        true
    }

    // ---- abstract methods
    /// tableList(): lowercase table name => table name
    fn table_list(&mut self) -> Vec<(String, String)>;
    /// hasTable($tableName)
    fn has_table(&mut self, table: &str) -> bool;
    /// fieldList($table): field name => spec
    fn field_list(&mut self, table: &str) -> Vec<(String, String)>;
    /// indexList($table): index name => spec
    fn index_list(&mut self, table: &str) -> Vec<(String, IndexSpec)>;
    /// indexKey($table, $index, $spec): the name of an index in the database
    fn index_key(&self, table: &str, index: &str) -> String;
    /// createTable($table, $fields, $indexes, $options): creates a table with its fields and indexes; `options` is the MySQLDatabase entry (`ENGINE=…`)
    fn create_table(&mut self, table: &str, fields: &[(String, String)], indexes: &[(String, IndexSpec)], options: Option<&str>);
    /// createField($table, $field, $spec)
    fn create_field(&mut self, table: &str, field: &str, spec: &str);
    /// alterField($tableName, $fieldName, $fieldSpec)
    fn alter_field(&mut self, table: &str, field: &str, spec: &str);
    /// createIndex($tableName, $indexName, $indexSpec)
    fn create_index(&mut self, table: &str, index: &str, spec: &IndexSpec);
    /// alterIndex($tableName, $indexName, $indexSpec)
    fn alter_index(&mut self, table: &str, index: &str, spec: &IndexSpec);
    /// dbDataType($type)
    fn db_data_type(&self, ty: &str) -> String;
    /// alterTable($tableName, …): applies the collected changes of a table
    fn alter_table(&mut self, table: &str, changes: &TableChanges);
    /// renameTable($oldTableName, $newTableName)
    fn rename_table(&mut self, old: &str, new: &str);
    /// renameField($tableName, $oldName, $newName)
    fn rename_field(&mut self, table: &str, old: &str, new: &str);
    /// checkAndRepairTable($tableName)
    fn check_and_repair_table(&mut self, table: &str) -> bool;
    /// IdColumn($asDbValue, $hasAutoIncPK): the spec of the ID column
    fn id_column(&mut self, as_db_value: bool, has_auto_inc_pk: bool) -> String;
    /// `$this->{$spec['type']}($spec['parts'])`
    fn type_spec(&mut self, ty: &str, parts: &Parts) -> String;
    /// `SHOW TABLE STATUS` Engine of a table
    fn table_engine(&mut self, table: &str) -> String;
    /// makeGenerated($spec, $origSpec, $expression, $generationType): the column spec turned into a generated column's spec; the default returns the spec unchanged
    fn make_generated(&mut self, spec: &str, orig_parts: &Parts, expression: &str, generation_type: &str) -> String {
        let _ = (orig_parts, expression, generation_type);
        spec.to_string()
    }
    /// needRebuildColumn($existingSpec, $newSpec): whether a column must be rebuilt (dropped and re-added) to change its spec; the default is false
    fn need_rebuild_column(&self, _existing: &str, _new: &str) -> bool {
        false
    }

    // ---- provided

    /// quiet($quiet = true)
    fn quiet(&mut self, quiet: bool) {
        self.state().supress_output = quiet;
    }

    /// isSchemaUpdating()
    fn is_schema_updating(&mut self) -> bool {
        self.state().schema_is_updating
    }

    /// doesSchemaNeedUpdating(): there are changes collected
    fn does_schema_need_updating(&mut self) -> bool {
        self.state().transaction.as_ref().is_some_and(|t| !t.is_empty())
    }

    /// transInitTable($table)
    fn trans_init_table(&mut self, table: &str) {
        self.state().init_table(table);
    }

    /// determineIndexType($spec): the `type` of an array spec, the word before `(` of a string
    /// spec (lower case), else `index`
    fn determine_index_type(&self, spec: &PhpValue) -> String {
        match spec {
            PhpValue::Array(_) => match spec.get("type").filter(|t| !t.is_null()) {
                Some(t) => t.to_php_string(),
                None => "index".into(),
            },
            s => match INDEX_TYPE.captures(&s.to_php_string()) {
                Some(m) => m["type"].to_lowercase(),
                None => "index".into(),
            },
        }
    }

    /// clearCachedFieldlist($tableName = null)
    fn clear_cached_fieldlist(&mut self, _table_name: Option<&str>) -> bool {
        true
    }

    /// cancelSchemaUpdate()
    fn cancel_schema_update(&mut self) {
        self.state().transaction = None;
        self.state().schema_is_updating = false;
    }

    /// transCreateTable()
    fn trans_create_table(&mut self, table: &str, options: Option<String>) {
        let t = self.state().trans();
        let changes = TableChanges { command: "create".into(), options, ..Default::default() };
        match t.iter_mut().find(|(n, _)| n == table) {
            Some(e) => e.1 = changes,
            None => t.push((table.to_string(), changes)),
        }
    }

    /// transAlterTable(): records a table alteration (its options) to run later
    fn trans_alter_table(&mut self, table: &str, options: Option<String>) {
        self.state().init_table(table).options = options;
    }

    /// transCreateField(): records a field to create later
    fn trans_create_field(&mut self, table: &str, field: &str, schema: &str) {
        let c = self.state().init_table(table);
        set_kv(&mut c.new_fields, field, schema.to_string());
    }

    /// transCreateIndex(): records an index to create later
    fn trans_create_index(&mut self, table: &str, index: &str, spec: IndexSpec) {
        let c = self.state().init_table(table);
        set_kv(&mut c.new_indexes, index, spec);
    }

    /// transAlterField(): records a field to alter later
    fn trans_alter_field(&mut self, table: &str, field: &str, schema: &str) {
        let c = self.state().init_table(table);
        set_kv(&mut c.altered_fields, field, schema.to_string());
    }

    /// transAlterIndex(): records an index to alter (or drop) later
    fn trans_alter_index(&mut self, table: &str, index: &str, spec: AlteredIndex) {
        let c = self.state().init_table(table);
        set_kv(&mut c.altered_indexes, index, spec);
    }

    /// DBSchemaManager::dontRequireTable()
    fn dont_require_table(&mut self, table: &str) {
        let lower = table.to_lowercase();
        let Some(from) = self.state().table_list.iter().find(|(k, _)| *k == lower).map(|(_, v)| v.clone()) else {
            return;
        };
        let prefix = format!("_obsolete_{table}");
        let mut suffix = 0;
        let mut rename_to = prefix.clone();
        while self.state().has_table(&rename_to) {
            suffix = if suffix > 0 { suffix + 1 } else { 2 };
            rename_to = format!("{prefix}{suffix}");
        }
        self.rename_table(&from, &rename_to);
        self.alteration_message(&format!("Table {table}: renamed to {rename_to}"), "obsolete");
    }

    /// DBSchemaManager::requireIndex()
    fn require_index(&mut self, table: &str, index: &str, spec: &IndexSpec) {
        let new_table = !self.state().has_table(table);
        let spec_string = self.convert_index_spec(spec);
        let mut old: Option<String> = None;
        if !new_table {
            let key = self.index_key(table, index);
            let list = self.index_list(table);
            if let Some((_, o)) = list.iter().find(|(k, _)| *k == key) {
                old = Some(self.convert_index_spec(o));
            }
        }
        match old {
            None => {
                self.trans_create_index(table, index, spec.clone());
                self.alteration_message(&format!("Index {table}.{index}: created as {spec_string}"), "created");
            }
            Some(old) if old != spec_string => {
                self.trans_alter_index(table, index, AlteredIndex::Spec(spec.clone()));
                self.alteration_message(
                    &format!("Index {table}.{index}: changed to '{spec_string}' <i class=\"build-info-before\">(from '{old}')</i>"),
                    "changed",
                );
            }
            _ => {}
        }
    }

    /// DBSchemaManager::dontRequireIndex()
    fn dont_require_index(&mut self, table: &str, index: &str) {
        if !self.state().has_table(table) {
            return;
        }
        let key = self.index_key(table, index);
        let list = self.index_list(table);
        if let Some((_, old)) = list.iter().find(|(k, _)| *k == key) {
            let old = self.convert_index_spec(old);
            self.trans_alter_index(table, index, AlteredIndex::Drop);
            self.alteration_message(
                &format!("Index {table}.{index}: dropped <i class=\"build-info-before\">(from {old})</i>"),
                "deleted",
            );
        }
    }

    /// implodeColumnList()
    fn implode_column_list(&self, columns: &[String]) -> String {
        if columns.is_empty() {
            return String::new();
        }
        format!("\"{}\"", columns.join("\",\""))
    }

    /// implodeIndexColumnList()
    fn implode_index_column_list(&self, columns: &[String], index_type: &str) -> String {
        if columns.is_empty() {
            return String::new();
        }
        if index_type != "index" && index_type != "unique" {
            return self.implode_column_list(columns);
        }
        columns
            .iter()
            .map(|col| {
                let lower = col.to_lowercase();
                let dir = if lower.ends_with(" asc") {
                    Some(("ASC", col.len() - 4))
                } else if lower.ends_with(" desc") {
                    Some(("DESC", col.len() - 5))
                } else {
                    None
                };
                match dir {
                    Some((d, end)) if end > 0 => format!("\"{}\" {d}", col[..end].trim()),
                    _ => format!("\"{col}\" ASC"),
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// explodeColumnString() + implodeColumnList()
    fn quote_column_spec_string(&self, spec: &str) -> String {
        let bits = explode_column_string(spec);
        self.implode_column_list(&bits)
    }

    /// convertIndexSpec()
    fn convert_index_spec(&self, spec: &IndexSpec) -> String {
        format!("{} ({})", spec.ty, self.implode_index_column_list(&spec.columns, &spec.ty))
    }

    /// hasField()
    fn has_field(&mut self, table: &str, field: &str) -> bool {
        if !self.has_table(table) {
            return false;
        }
        self.field_list(table).iter().any(|(k, _)| k == field)
    }

    /// DBSchemaManager::requireField()
    fn require_field(&mut self, table: &str, field: &str, spec: &FieldSpec) {
        let mut spec_orig = spec.clone();
        if let FieldSpec::Arr { parts, .. } = &mut spec_orig {
            parts.name = field.to_string();
        }
        let mut spec_str = match &spec_orig {
            FieldSpec::Str(s) => s.clone(),
            FieldSpec::Arr { ty, parts, .. } => self.type_spec(ty, parts),
        };
        if !self.supports_collations() {
            spec_str = regex::Regex::new(r" *character set [^ ]+( collate [^ ]+)?( |$)").unwrap().replace_all(&spec_str, "$2").into_owned();
        }
        let new_table = !self.state().has_table(table);
        let mut spec_value = spec_str.clone();
        // We need to get db-specific versions of the ID column
        if let FieldSpec::Str(s) = &spec_orig {
            if *s == self.id_column(false, true) || *s == self.id_column(true, true) {
                spec_value = self.id_column(true, true);
            }
        }
        let mut field_value = String::new();
        if !new_table {
            if let Some((_, v)) = self.field_list(table).into_iter().find(|(k, _)| k == field) {
                field_value = v;
            }
        }
        // Get the version of the field as we would create it
        let spec_orig_str = match &spec_orig {
            FieldSpec::Str(s) => s.clone(),
            FieldSpec::Arr { ty, parts, generated } => {
                let mut s = self.type_spec(ty, parts);
                if let Some((expr, gtype)) = generated {
                    spec_value = self.make_generated(&spec_value, parts, expr, gtype);
                    s = self.make_generated(&s, parts, expr, gtype);
                }
                s
            }
        };
        if new_table || field_value.is_empty() {
            self.trans_create_field(table, field, &spec_orig_str);
            self.alteration_message(&format!("Field {table}.{field}: created as {spec_orig_str}"), "created");
        } else if field_value != spec_value {
            // If enums/sets are being modified, then we need to fix existing data in the table.
            let re = regex::Regex::new(r#"(?i)^(enum|set)\s*\(['"](?P<values>[^'"]+)['"]\).*"#).unwrap();
            if let (Some(sm), Some(om)) = (re.captures(&spec_value), re.captures(&spec_orig_str)) {
                let split = regex::Regex::new(r"'\s*,\s*'").unwrap();
                let new: Vec<&str> = split.split(sm.name("values").unwrap().as_str()).collect();
                let old: Vec<&str> = split.split(om.name("values").unwrap().as_str()).collect();
                let holder: Vec<&str> = old.into_iter().filter(|c| !new.contains(c)).collect();
                if !holder.is_empty() {
                    let default_sql = spec_orig_str.split("default ").nth(1).unwrap_or("NULL").to_string();
                    let q = format!(
                        "UPDATE \"{table}\" SET \"{field}\" = {default_sql} WHERE \"{field}\" IN ({})",
                        DB::placeholders(holder.len())
                    );
                    let params: Vec<PhpValue> = holder.iter().map(|h| PhpValue::Str(h.to_string())).collect();
                    let amount = self.prepared_query(&q, &params);
                    self.alteration_message(&format!("Changed {amount} rows to default value of field {field} (Value: {default_sql})"), "");
                }
            }
            self.trans_alter_field(table, field, &spec_orig_str);
            if self.need_rebuild_column(&field_value, &spec_orig_str) {
                let c = self.state().init_table(table);
                if !c.rebuild_cols.iter().any(|f| f == field) {
                    c.rebuild_cols.push(field.to_string());
                }
            }
            self.alteration_message(
                &format!("Field {table}.{field}: changed to '{spec_value}' <i class=\"build-info-before\">(from '{field_value}')</i>"),
                "changed",
            );
        }
    }

    /// dontRequireField()
    fn dont_require_field(&mut self, table: &str, field: &str) {
        let list = self.field_list(table);
        if list.iter().any(|(k, _)| k == field) {
            let mut suffix = 0;
            let name = |s: i32| if s > 0 { format!("_obsolete_{field}{s}") } else { format!("_obsolete_{field}") };
            while list.iter().any(|(k, _)| *k == name(suffix).to_lowercase()) {
                suffix = if suffix > 0 { suffix + 1 } else { 2 };
            }
            let new = name(suffix);
            self.rename_field(table, field, &new);
            self.alteration_message(&format!("Field {table}.{field}: renamed to {table}.{new}"), "obsolete");
        }
    }

    /// alterationMessage()
    fn alteration_message(&self, message: &str, ty: &str) {
        if self.supress_output() {
            return;
        }
        DB::alteration_message(message, ty);
    }

    /// fixTableCase()
    fn fix_table_case(&mut self, table: &str) {
        let tables = self.table_list();
        let lower = table.to_lowercase();
        let Some((_, current)) = tables.into_iter().find(|(k, _)| *k == lower) else { return };
        if current == table {
            return;
        }
        self.alteration_message(&format!("Table {table}: renamed from {current}"), "repaired");
        let temp = format!("__TEMP__{table}");
        self.rename_table(&current, &temp);
        self.rename_table(&temp, table);
    }
}

/// DBSchemaManager::schemaUpdate(): collect the changes `callback` requires, then apply them
pub fn schema_update(sm: &mut dyn DBSchemaManager, callback: &mut dyn FnMut(&mut dyn DBSchemaManager)) {
    sm.state().schema_is_updating = true;
    let tables = sm.table_list();
    sm.state().table_list = tables;
    sm.state().transaction = Some(vec![]);
    callback(sm);
    if !sm.state().schema_is_updating {
        sm.state().transaction = None;
        return;
    }
    let trans = sm.state().transaction.take().unwrap_or_default();
    for (table, changes) in &trans {
        match changes.command.as_str() {
            "create" => sm.create_table(table, &changes.new_fields, &changes.new_indexes, changes.options.as_deref()),
            "alter" => sm.alter_table(table, changes),
            _ => {}
        }
    }
    sm.state().transaction = None;
    sm.state().schema_is_updating = false;
}

/// DBSchemaManager::requireTable(). `field_schema` holds DBField specs (`Varchar(255)`), turned into
/// requireField() calls by DBField::requireField() (`db_field_schema::require_field_spec`).
pub fn require_table(
    sm: &mut dyn DBSchemaManager,
    table: &str,
    field_schema: &[(String, String)],
    index_schema: &[(String, IndexReq)],
    has_auto_inc_pk: bool,
    options: Option<String>,
) {
    if !sm.state().has_table(table) {
        sm.trans_create_table(table, options);
        sm.alteration_message(&format!("Table {table}: created"), "created");
    } else {
        let class = sm.class();
        if Config::for_class(class).get_bool("fix_table_case_on_build") {
            sm.fix_table_case(table);
        }
        if can_check_and_repair_table(class, table) {
            sm.check_and_repair_table(table);
        }
        // Check if options changed
        let mut changed = false;
        if let Some(o) = &options {
            if let Some(engine) = o.split_whitespace().find_map(|w| w.strip_prefix("ENGINE=")) {
                changed = sm.table_engine(table) != engine;
            }
        }
        if changed {
            sm.trans_alter_table(table, options);
        }
    }
    if !field_schema.iter().any(|(n, _)| n == "ID") {
        let id = sm.id_column(false, has_auto_inc_pk);
        sm.require_field(table, "ID", &FieldSpec::Str(id));
    }
    for (name, spec) in field_schema {
        crate::orm::field_type::db_field_schema::require_field_spec(sm, table, name, spec, has_auto_inc_pk);
    }
    for (name, spec) in index_schema {
        match spec {
            IndexReq::False => sm.dont_require_index(table, name),
            IndexReq::Spec(s) => sm.require_index(table, name, s),
        }
    }
    // Check and display notice about $table_name
    if let Some(class) = table_name_warning(table) {
        if !TABLE_NAME_INFO_SENT.with(|s| s.get()) {
            sm.alteration_message(
                "<strong>Please note:</strong> It is strongly recommended to define a\ntable_name for all namespaced models. Not defining a table_name may cause generated table\nnames to be too long and may not be supported by your current database engine.",
                "error",
            );
            TABLE_NAME_INFO_SENT.with(|s| s.set(true));
        }
        sm.alteration_message(&format!("table_name not set for class {class}"), "notice");
    }
}

fn set_kv<T>(list: &mut Vec<(String, T)>, key: &str, value: T) {
    match list.iter_mut().find(|(k, _)| k == key) {
        Some(e) => e.1 = value,
        None => list.push((key.to_string(), value)),
    }
}

/// explodeColumnString()
pub fn explode_column_string(spec: &str) -> Vec<String> {
    let re = regex::Regex::new(r"(.*\(\s*)|(\s*\).*)").unwrap();
    let contained = re.replace_all(spec, "");
    let trimmed = contained.trim_matches(|c| c == '(' || c == '"' || c == ')' || c == ' ');
    regex::Regex::new(r#""?\s*,\s*"?"#).unwrap().split(trimmed).map(|s| s.to_string()).collect()
}
