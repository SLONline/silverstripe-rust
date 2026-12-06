//! Versioned::augmentSQLVersionedArchive() for the reading mode `Archive.<date>.<stage>` (`?archiveDate=`):
//! every versioned table a SELECT reads (`Table` or `Table_Live`) is read from `Table_Versions` at the latest
//! version of the record edited on or before the date in that stage (`WasDraft` / `WasPublished`), without
//! deleted versions, with `RecordID` as `ID`. The Rust queries name the stage tables directly, so the rewrite
//! replaces each `FROM` / `JOIN` table reference with that version set (a derived table under the same name).

use std::collections::{HashMap, HashSet};

use super::data_object_schema::DataObjectSchema;
use super::Stage;

/// the reading mode `Archive.<date>.<stage>`
#[derive(Clone, Debug, PartialEq)]
pub struct ArchiveMode {
    /// the archive date (compared with `LastEdited`)
    pub date: String,
    /// the stage whose versions are read (`WasDraft` / `WasPublished`)
    pub stage: Stage,
}

/// the versioned tables of the database: table => (base table, columns of the draft table)
#[derive(Default)]
pub struct VersionedTables {
    /// table => (base table, columns of the draft table)
    pub tables: HashMap<String, (String, Vec<String>)>,
}

impl VersionedTables {
    /// read from information_schema: the tables with a `_Versions` table of a registered class
    pub fn load(rows: &[(String, String)]) -> VersionedTables {
        let names: HashSet<&str> = rows.iter().map(|(t, _)| t.as_str()).collect();
        let mut columns: HashMap<&str, Vec<String>> = HashMap::new();
        for (t, c) in rows {
            columns.entry(t.as_str()).or_default().push(c.clone());
        }
        let mut tables = HashMap::new();
        for class in DataObjectSchema::registered_classes() {
            let table = DataObjectSchema::table_name(class);
            if !names.contains(table.as_str()) || !names.contains(format!("{table}_Versions").as_str()) {
                continue;
            }
            let base = DataObjectSchema::base_data_table(class);
            tables.insert(table.clone(), (base, columns.get(table.as_str()).cloned().unwrap_or_default()));
        }
        VersionedTables { tables }
    }
}

fn quote_str(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "''"))
}

/// `RecordID`, `Version` of the latest non-deleted version of each record at the date in the stage
fn latest_versions(base: &str, mode: &ArchiveMode) -> String {
    let column = if mode.stage == Stage::Live { "WasPublished" } else { "WasDraft" };
    format!(
        "SELECT `{base}_Versions`.`RecordID`, `{base}_Versions`.`Version` FROM `{base}_Versions` INNER JOIN (SELECT `RecordID`, MAX(`Version`) AS `LatestVersion` FROM `{base}_Versions` WHERE `LastEdited` <= {date} AND `{column}` = 1 GROUP BY `RecordID`) AS `{base}_Versions_Latest` ON `{base}_Versions_Latest`.`RecordID` = `{base}_Versions`.`RecordID` AND `{base}_Versions_Latest`.`LatestVersion` = `{base}_Versions`.`Version` WHERE `{base}_Versions`.`WasDeleted` = 0",
        date = quote_str(&mode.date)
    )
}

/// the version set of a table: its columns from `_Versions` (RecordID as ID) at the archived versions
fn derived(table: &str, base: &str, columns: &[String], mode: &ArchiveMode) -> String {
    let cols: Vec<String> = columns
        .iter()
        .map(|c| if c == "ID" { format!("`{table}_Versions`.`RecordID` AS `ID`") } else { format!("`{table}_Versions`.`{c}`") })
        .collect();
    format!(
        "(SELECT {} FROM `{table}_Versions` INNER JOIN ({}) AS `{table}_Archived` ON `{table}_Archived`.`RecordID` = `{table}_Versions`.`RecordID` AND `{table}_Archived`.`Version` = `{table}_Versions`.`Version`)",
        cols.join(", "),
        latest_versions(base, mode)
    )
}

/// rewrite the versioned table references of a SELECT
pub fn rewrite(sql: &str, tables: &VersionedTables, mode: &ArchiveMode) -> String {
    let trimmed = sql.trim_start();
    if !(trimmed.len() >= 6 && trimmed[..6].eq_ignore_ascii_case("SELECT")) {
        return sql.to_string();
    }
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r#"(?i)\b(FROM|JOIN)(\s+)([`"])([A-Za-z0-9_]+)([`"])(\s+(?:AS\s+)?[`"][^`"]+[`"])?"#).unwrap()
    });
    re.replace_all(sql, |c: &regex::Captures| {
        let name = &c[4];
        let table = name.strip_suffix("_Live").unwrap_or(name);
        match tables.tables.get(table) {
            Some((base, columns)) if c[3] == c[5] => {
                let alias = c.get(6).map(|a| a.as_str().to_string()).unwrap_or_else(|| format!(" AS `{name}`"));
                format!("{}{}{}{}", &c[1], &c[2], derived(table, base, columns, mode), alias)
            }
            _ => c[0].to_string(),
        }
    })
    .into_owned()
}
