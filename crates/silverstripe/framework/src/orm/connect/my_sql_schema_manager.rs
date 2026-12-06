//! SilverStripe\ORM\Connect\MySQLSchemaManager – DBSchemaManager for MySQL: DDL statements, reading
//! the current schema back (`SHOW FULL FIELDS`, `SHOW INDEXES`) and the column type strings.

use std::collections::HashMap;

use super::db_schema_manager::{col, AlteredIndex, DBSchemaManager, IndexSpec, Parts, Rows, SchemaState, TableChanges};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// MySQLSchemaManager::ID: the key of the MySQL options (`ENGINE=…`) in table options
pub const ID: &str = "MySQLDatabase";
/// MySQLSchemaManager::class
pub const MY_SQL_SCHEMA_MANAGER: &str = "SilverStripe\\ORM\\Connect\\MySQLSchemaManager";
/// MySQLDatabase.charset / collation
pub const CHARSET: &str = "utf8mb4";
/// MySQLDatabase.collation
pub const COLLATION: &str = "utf8mb4_unicode_ci";

/// `$this->database` of a schema manager: what it runs its queries on (the request's DataStore, or
/// a MySQLDatabase)
pub trait SchemaConn {
    /// query($sql): the rows and the affected rows
    fn query(&self, sql: &str) -> Result<(Rows, u64), String>;
    /// preparedQuery($sql, $parameters) of a statement: the affected rows and the generated id
    fn prepared_exec(&self, sql: &str, params: &[PhpValue]) -> Result<(u64, u64), String>;
}

impl SchemaConn for DataStore {
    fn query(&self, sql: &str) -> Result<(Rows, u64), String> {
        DataStore::query(self, sql)
    }
    fn prepared_exec(&self, sql: &str, params: &[PhpValue]) -> Result<(u64, u64), String> {
        DataStore::prepared_exec(self, sql, params)
    }
}

/// `SilverStripe\ORM\Connect\MySQLSchemaManager`: DBSchemaManager for MySQL.
pub struct MySQLSchemaManager<'a> {
    /// `$this->database`: where the schema queries run.
    pub ds: &'a dyn SchemaConn,
    state: SchemaState,
    /// MySQLSchemaManager::$_cache_collation_info
    collation_info: HashMap<String, String>,
    version: Option<String>,
}

/// mysqli::real_escape_string()
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\0' => out.push_str("\\0"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\x1a' => out.push_str("\\Z"),
            c => out.push(c),
        }
    }
    out
}

fn s(v: &PhpValue) -> String {
    match v {
        PhpValue::Null => String::new(),
        v => v.to_php_string(),
    }
}

impl<'a> MySQLSchemaManager<'a> {
    /// A schema manager on a connection.
    pub fn new(ds: &'a dyn SchemaConn) -> Self {
        MySQLSchemaManager { ds, state: SchemaState::default(), collation_info: HashMap::new(), version: None }
    }

    /// setDatabase(Database $database)
    pub fn set_database(&mut self, database: &'a dyn SchemaConn) {
        self.ds = database;
    }

    /// MySQLDatabase::getVersion(): `SELECT VERSION()`, cached
    pub fn get_version(&mut self) -> String {
        if self.version.is_none() {
            let rows = self.query("SELECT VERSION()");
            self.version = Some(rows.first().and_then(|r| r.first()).map(|(_, v)| s(v)).unwrap_or_default());
        }
        self.version.clone().unwrap()
    }

    /// MySQLDatabase::getSelectedDatabase()
    pub fn get_selected_database(&mut self) -> String {
        let rows = self.query("SELECT DATABASE()");
        rows.first().and_then(|r| r.first()).map(|(_, v)| s(v)).unwrap_or_default()
    }

    /// shouldUseIntegerWidth(): MySQL 8.0.17 stopped reporting the width attribute for integers
    fn should_use_integer_width(&mut self) -> bool {
        let v = self.get_version();
        if v.contains("MariaDB") {
            return true;
        }
        version_lt(&v, "8.0.17")
    }

    /// defaultClause()
    fn default_clause(&self, values: &Parts) -> String {
        let Some(default) = &values.default else { return String::new() };
        let mut d = default.clone();
        if values.datatype == "decimal" {
            if !default.is_numeric() || values.precision.is_none() {
                return String::new();
            }
            let precision = values.precision.clone().unwrap();
            let decs = precision.split_once(',').map(|(_, d)| d.trim().parse::<usize>().unwrap_or(0)).unwrap_or(0);
            let n = default.as_number().unwrap_or(0.0);
            d = PhpValue::Str(crate::php_ops::number_format(n, decs).replace(',', ""));
        }
        format!(" default {}", self.quote_string(&s(&d)))
    }

    /// getIndexSqlDefinition()
    fn index_sql_definition(&self, name: &str, spec: &IndexSpec) -> String {
        if spec.ty == "using" {
            format!("index \"{name}\" using ({})", self.implode_index_column_list(&spec.columns, &spec.ty))
        } else {
            format!("{} \"{name}\" ({})", spec.ty, self.implode_index_column_list(&spec.columns, &spec.ty))
        }
    }

    /// isView()
    fn is_view(&mut self, table: &str) -> bool {
        let rows = self.query(&format!("SHOW /*!50002 FULL*/ TABLES LIKE '{table}'"));
        rows.first().map(|r| s(col(r, "Table_type")).to_uppercase() == "VIEW").unwrap_or(false)
    }

    fn run_table_check_command(&mut self, sql: &str) -> bool {
        for r in self.query(sql) {
            if s(col(&r, "Msg_text")).to_lowercase() != "ok" {
                return false;
            }
        }
        true
    }

    /// databaseExists()
    pub fn database_exists(&mut self, name: &str) -> bool {
        let q = self.quote_string(name).replace('%', "\\%").replace('_', "\\_");
        !self.query(&format!("SHOW DATABASES LIKE {q}")).is_empty()
    }

    /// databaseList()
    pub fn database_list(&mut self) -> Vec<String> {
        self.query("SHOW DATABASES").iter().filter_map(|r| r.first().map(|(_, v)| s(v))).collect()
    }

    /// dropDatabase()
    pub fn drop_database(&mut self, name: &str) {
        self.query(&format!("DROP DATABASE \"{name}\""));
    }

    /// createDatabase()
    pub fn create_database(&mut self, name: &str) {
        self.query(&format!("CREATE DATABASE \"{name}\" DEFAULT CHARACTER SET {CHARSET} DEFAULT COLLATE {COLLATION}"));
    }

    /// enumValuesForField()
    pub fn enum_values_for_field(&mut self, table: &str, field: &str) -> Vec<String> {
        let rows = self.query(&format!("DESCRIBE \"{table}\" \"{field}\""));
        let ty = rows.first().map(|r| s(col(r, "Type"))).unwrap_or_default();
        regex::Regex::new(r"'[^,]+'")
            .unwrap()
            .find_iter(&ty)
            .map(|m| stripslashes(m.as_str().trim_matches('\'')))
            .collect()
    }

    /// normaliseGeneratedColumnExpression(): MySQL returns generation expressions with backtick quotes,
    /// lower case keywords, charset introducers and extra brackets; normalise them to the way SilverStripe
    /// writes them (ANSI quotes, upper case keywords) so they compare equal
    pub fn normalise_generated_column_expression(&self, expression: &str) -> String {
        super::generated_expression::normalise(expression, CHARSET)
    }
}

fn version_lt(a: &str, b: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> { v.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).take(3).map(|p| p.parse().unwrap_or(0)).collect() };
    parse(a) < parse(b)
}

/// getGeneratedType($spec): STORED or VIRTUAL at the end of a column spec, else empty
fn get_generated_type(spec: &str) -> String {
    let u = spec.to_uppercase();
    if u.ends_with("STORED") {
        "STORED".into()
    } else if u.ends_with("VIRTUAL") {
        "VIRTUAL".into()
    } else {
        String::new()
    }
}

impl DBSchemaManager for MySQLSchemaManager<'_> {
    fn state(&mut self) -> &mut SchemaState {
        &mut self.state
    }

    fn class(&self) -> &'static str {
        MY_SQL_SCHEMA_MANAGER
    }

    fn supress_output(&self) -> bool {
        self.state.supress_output
    }

    fn alter_field(&mut self, table: &str, field: &str, spec: &str) {
        self.query(&format!("ALTER TABLE \"{table}\" CHANGE \"{field}\" \"{field}\" {spec}"));
    }

    fn create_index(&mut self, table: &str, index: &str, spec: &IndexSpec) {
        let def = self.index_sql_definition(index, spec);
        self.query(&format!("ALTER TABLE \"{table}\" ADD {def}"));
    }

    fn alter_index(&mut self, table: &str, index: &str, spec: &IndexSpec) {
        self.query(&format!("ALTER TABLE \"{table}\" DROP INDEX \"{index}\""));
        let columns = self.implode_index_column_list(&spec.columns, &spec.ty);
        self.query(&format!("ALTER TABLE \"{table}\" ADD {} \"{index}\" {columns}", spec.ty));
    }

    fn db_data_type(&self, ty: &str) -> String {
        if ty == "unsigned integer" { "UNSIGNED".into() } else { String::new() }
    }

    fn query(&mut self, sql: &str) -> Rows {
        match self.ds.query(sql) {
            Ok((rows, _)) => rows,
            Err(e) => panic!("Couldn't run query: {sql} | {e}"),
        }
    }

    fn prepared_query(&mut self, sql: &str, params: &[PhpValue]) -> u64 {
        self.ds.prepared_exec(sql, params).map(|(a, _)| a).unwrap_or(0)
    }

    fn quote_string(&self, v: &str) -> String {
        format!("'{}'", escape(v))
    }

    /// createTable()
    fn create_table(&mut self, table: &str, fields: &[(String, String)], indexes: &[(String, IndexSpec)], options: Option<&str>) {
        let add_options = options.filter(|o| !o.is_empty()).unwrap_or("ENGINE=InnoDB");
        let mut fields = fields.to_vec();
        if !fields.iter().any(|(k, _)| k == "ID") {
            fields.push(("ID".into(), "int(11) not null auto_increment".into()));
        }
        let mut field_schemas = String::new();
        for (k, v) in &fields {
            field_schemas += &format!("\"{k}\" {v},\n");
        }
        let mut index_schemas = String::new();
        for (k, v) in indexes {
            index_schemas += &(self.index_sql_definition(k, v) + ",\n");
        }
        self.query(&format!(
            "CREATE  TABLE \"{table}\" (\n\t\t\t\t{field_schemas}\n\t\t\t\t{index_schemas}\n\t\t\t\tprimary key (ID)\n\t\t\t) {add_options}"
        ));
    }

    /// alterTable()
    fn alter_table(&mut self, table: &str, changes: &TableChanges) {
        if self.is_view(table) {
            self.alteration_message(&format!("Table {table} not changed as it is a view"), "changed");
            return;
        }
        let mut alter = vec![];
        for (k, v) in &changes.new_fields {
            alter.push(format!("ADD \"{k}\" {v}"));
        }
        for (k, v) in &changes.new_indexes {
            alter.push(format!("ADD {}", self.index_sql_definition(k, v)));
        }
        for (k, v) in &changes.altered_fields {
            if changes.rebuild_cols.contains(k) {
                continue;
            }
            alter.push(format!("CHANGE \"{k}\" \"{k}\" {v}"));
        }
        for (k, v) in &changes.altered_indexes {
            alter.push(format!("DROP INDEX \"{k}\""));
            if let AlteredIndex::Spec(spec) = v {
                alter.push(format!("ADD {}", self.index_sql_definition(k, spec)));
            }
        }
        for k in &changes.rebuild_cols {
            let Some((_, v)) = changes.altered_fields.iter().find(|(f, _)| f == k) else { continue };
            alter.push(format!("DROP \"{k}\""));
            alter.push(format!("ADD \"{k}\" {v}"));
        }
        if let Some(o) = changes.options.as_deref().filter(|o| !o.is_empty()) {
            self.query(&format!("ALTER TABLE \"{table}\" {o}"));
            self.alteration_message(&format!("Table {table} options changed: {o}"), "changed");
        }
        // PHP runs the ALTER even without alterations (MySQL accepts `ALTER TABLE "x" `)
        self.query(&format!("ALTER TABLE \"{table}\" {}", alter.join(",\n")));
    }

    fn create_field(&mut self, table: &str, field: &str, spec: &str) {
        self.query(&format!("ALTER TABLE \"{table}\" ADD \"{field}\" {spec}"));
    }

    fn rename_table(&mut self, old: &str, new: &str) {
        if !self.has_table(old) {
            panic!("Table {old} does not exist.");
        }
        self.query(&format!("ALTER TABLE \"{old}\" RENAME \"{new}\""));
    }

    fn rename_field(&mut self, table: &str, old: &str, new: &str) {
        let list = self.field_list(table);
        if let Some((_, spec)) = list.iter().find(|(k, _)| k == old) {
            self.query(&format!("ALTER TABLE \"{table}\" CHANGE \"{old}\" \"{new}\" {spec}"));
        }
    }

    /// checkAndRepairTable()
    fn check_and_repair_table(&mut self, table: &str) -> bool {
        if self.run_table_check_command(&format!("CHECK TABLE \"{table}\"")) {
            return true;
        }
        self.alteration_message(&format!("Table {table}: repaired"), "repaired");
        self.run_table_check_command(&format!("REPAIR TABLE \"{table}\""))
    }

    /// hasTable()
    fn has_table(&mut self, table: &str) -> bool {
        let q = self.quote_string(table).replace('_', "\\_");
        !self.query(&format!("SHOW TABLES LIKE {q}")).is_empty()
    }

    /// fieldList()
    fn field_list(&mut self, table: &str) -> Vec<(String, String)> {
        let fields = self.query(&format!("SHOW FULL FIELDS IN \"{table}\""));
        let mut out = vec![];
        for f in fields {
            let mut spec = s(col(&f, "Type"));
            let null = s(col(&f, "Null"));
            if null.is_empty() || null == "NO" {
                spec += " not null";
            }
            let collation = s(col(&f, "Collation"));
            if !collation.is_empty() && collation != "NULL" {
                if !self.collation_info.contains_key(&collation) {
                    let r = self.query(&format!("SHOW COLLATION LIKE '{collation}'"));
                    let charset = r.first().map(|r| s(col(r, "Charset"))).unwrap_or_default();
                    self.collation_info.insert(collation.clone(), charset);
                }
                spec += &format!(" character set {} collate {collation}", self.collation_info[&collation]);
            }
            let default = col(&f, "Default");
            let d = s(default);
            // `$field['Default'] || $field['Default'] === "0" || $field['Default'] === ''`
            if !default.is_null() && (crate::php_serialize::PhpValue::Str(d.clone()).truthy() || d == "0" || d.is_empty()) {
                spec += &format!(" default {}", self.quote_string(&d));
            }
            let mut extra = s(col(&f, "Extra"));
            if !extra.is_empty() {
                let name = s(col(&f, "Field"));
                if extra.ends_with(" GENERATED") {
                    let r = self.query(&format!(
                        "SELECT GENERATION_EXPRESSION FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_NAME = '{table}' AND COLUMN_NAME = '{name}'"
                    ));
                    let expr = r.first().map(|r| s(col(r, "GENERATION_EXPRESSION"))).unwrap_or_default();
                    extra = format!("AS ({}) {extra}", self.normalise_generated_column_expression(&expr));
                }
                spec += &format!(" {}", extra.replace(" GENERATED", ""));
            }
            out.push((s(col(&f, "Field")), spec));
        }
        out
    }

    /// indexKey(): MySQL simply uses the same index name as SilverStripe does internally
    fn index_key(&self, _table: &str, index: &str) -> String {
        index.to_string()
    }

    /// indexList()
    fn index_list(&mut self, table: &str) -> Vec<(String, IndexSpec)> {
        let rows = self.query(&format!("SHOW INDEXES IN \"{table}\""));
        // Key_name => (seq => column, type)
        let mut grouped: Vec<(String, Vec<(i64, String)>, String)> = vec![];
        for r in rows {
            let mut column = s(col(&r, "Column_name"));
            let collation = col(&r, "Collation");
            if !collation.is_null() && s(collation) != "NULL" {
                match s(collation).as_str() {
                    "A" => column += " ASC",
                    "D" => column += " DESC",
                    _ => {}
                }
            }
            let key = s(col(&r, "Key_name"));
            let seq = s(col(&r, "Seq_in_index")).parse::<i64>().unwrap_or(0);
            let index_type = s(col(&r, "Index_type"));
            let non_unique = s(col(&r, "Non_unique"));
            let ty = if index_type == "FULLTEXT" {
                "fulltext"
            } else if non_unique.is_empty() || non_unique == "0" {
                "unique"
            } else if index_type == "HASH" {
                "hash"
            } else if index_type == "RTREE" {
                "rtree"
            } else {
                "index"
            };
            match grouped.iter_mut().find(|(k, _, _)| *k == key) {
                Some(g) => {
                    g.1.push((seq, column));
                    g.2 = ty.into();
                }
                None => grouped.push((key, vec![(seq, column)], ty.into())),
            }
        }
        grouped
            .into_iter()
            .map(|(k, mut cols, ty)| {
                cols.sort_by_key(|(s, _)| *s);
                (k, IndexSpec { ty, columns: cols.into_iter().map(|(_, c)| c).collect() })
            })
            .collect()
    }

    /// tableList()
    fn table_list(&mut self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        for r in self.query("SHOW FULL TABLES WHERE Table_Type != 'VIEW'") {
            let t = r.first().map(|(_, v)| s(v)).unwrap_or_default();
            let l = t.to_lowercase();
            match out.iter_mut().find(|(k, _)| *k == l) {
                Some(e) => e.1 = t,
                None => out.push((l, t)),
            }
        }
        out
    }

    fn table_engine(&mut self, table: &str) -> String {
        let r = self.query(&format!("SHOW TABLE STATUS LIKE '{table}'"));
        r.first().map(|r| s(col(r, "Engine"))).unwrap_or_default()
    }

    /// IdColumn()
    fn id_column(&mut self, _as_db_value: bool, _has_auto_inc_pk: bool) -> String {
        let width = if self.should_use_integer_width() { "(11)" } else { "" };
        format!("int{width} not null auto_increment")
    }

    /// makeGenerated()
    fn make_generated(&mut self, spec: &str, orig_parts: &Parts, expression: &str, generation_type: &str) -> String {
        let expression = self.normalise_generated_column_expression(expression);
        // Remove any default and nullability from the schema
        let default = self.default_clause(orig_parts);
        let mut spec = spec.to_string();
        if !default.is_empty() {
            spec = spec.replace(&default, "");
        }
        spec = spec.replace(" not null", "");
        format!("{spec} AS ({expression}) {generation_type}")
    }

    /// needRebuildColumn()
    fn need_rebuild_column(&self, existing: &str, new: &str) -> bool {
        let (e, n) = (get_generated_type(existing), get_generated_type(new));
        if e.is_empty() && n.is_empty() {
            return false;
        }
        if e == "VIRTUAL" {
            return n != "VIRTUAL";
        }
        if e == "STORED" {
            return n == "VIRTUAL";
        }
        n == "VIRTUAL"
    }

    /// boolean(), date(), decimal(), enum(), set(), float(), int(), bigint(), datetime(), text(), time(),
    /// varchar(), year()
    fn type_spec(&mut self, ty: &str, values: &Parts) -> String {
        let int_width = |m: &mut Self, w: &str| if m.should_use_integer_width() { w.to_string() } else { String::new() };
        match ty {
            "boolean" => format!("tinyint{} unsigned not null{}", int_width(self, "(1)"), self.default_clause(values)),
            "date" => "date".into(),
            "decimal" => {
                let mut v = values.clone();
                if v.precision.as_deref().unwrap_or("").is_empty() {
                    v.precision = Some("1".into());
                }
                format!("decimal({}) not null{}", v.precision.clone().unwrap(), self.default_clause(&v))
            }
            "enum" | "set" => {
                let list: Vec<String> = values.enums.iter().map(|e| self.quote_string(e)).collect();
                format!("{ty}({}) character set {CHARSET} collate {COLLATION}{}", list.join(","), self.default_clause(values))
            }
            "float" => format!("float not null{}", self.default_clause(values)),
            "int" => format!("int{} not null{}", int_width(self, "(11)"), self.default_clause(values)),
            "bigint" => format!("bigint{} not null{}", int_width(self, "(20)"), self.default_clause(values)),
            "datetime" => "datetime".into(),
            "text" => format!("mediumtext character set {CHARSET} collate {COLLATION}{}", self.default_clause(values)),
            "time" => "time".into(),
            "varchar" => format!(
                "varchar({}) character set {CHARSET} collate {COLLATION}{}",
                values.precision.clone().unwrap_or_default(),
                self.default_clause(values)
            ),
            "year" => "year(4)".into(),
            other => panic!("MySQLSchemaManager has no column type {other}"),
        }
    }
}

/// stripslashes()
fn stripslashes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('0') => out.push('\0'),
                Some(n) => out.push(n),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    struct Log(RefCell<Vec<String>>);
    impl SchemaConn for Log {
        fn query(&self, sql: &str) -> Result<(Rows, u64), String> {
            self.0.borrow_mut().push(sql.into());
            Ok((vec![], 0))
        }
        fn prepared_exec(&self, sql: &str, _: &[PhpValue]) -> Result<(u64, u64), String> {
            self.0.borrow_mut().push(sql.into());
            Ok((0, 0))
        }
    }

    #[test]
    fn ddl_and_state() {
        let log = Log::default();
        let mut sm = MySQLSchemaManager::new(&log);
        sm.alter_field("T", "F", "int not null");
        sm.create_index("T", "I", &IndexSpec { ty: "index".into(), columns: vec!["A".into(), "B DESC".into()] });
        sm.alter_index("T", "I", &IndexSpec { ty: "unique".into(), columns: vec!["A".into()] });
        let q = log.0.borrow().clone();
        assert_eq!(q[0], "ALTER TABLE \"T\" CHANGE \"F\" \"F\" int not null");
        assert!(q[1].starts_with("ALTER TABLE \"T\" ADD "));
        assert_eq!(q[2..], ["ALTER TABLE \"T\" DROP INDEX \"I\"", "ALTER TABLE \"T\" ADD unique \"I\" \"A\" ASC"]);
        assert_eq!(sm.db_data_type("unsigned integer"), "UNSIGNED");
        assert_eq!(sm.db_data_type("x"), "");
        assert_eq!(sm.determine_index_type(&PhpValue::Str("fulltext (A,B)".into())), "fulltext");
        assert_eq!(sm.determine_index_type(&PhpValue::Str("A".into())), "index");
        assert!(!sm.does_schema_need_updating());
        sm.state().transaction = Some(vec![]);
        sm.trans_init_table("T");
        assert!(sm.does_schema_need_updating());
        sm.quiet(true);
        assert!(sm.supress_output());
        assert_eq!(get_generated_type("int AS (x) stored"), "STORED");
    }
}
