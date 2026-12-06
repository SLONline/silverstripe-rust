//! `SilverStripe\Dev\CsvBulkLoader` – imports the records of a CSV file (league/csv Reader): with a header
//! row or a `$columnMap`, relation columns (`$relationCallbacks`, `Relation.Field`), duplicate checks by
//! column or callback, and a preview that writes nothing.
//!
//! The importer methods PHP calls by name (`->method` column maps, relation and duplicate check callbacks)
//! are closures here; `import{Field}()` methods of the record class are not looked up (no class of the
//! port has one).

use std::rc::Rc;

use crate::orm::data_list::DataList;
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

use super::bulk_loader::{self, is_null_value, singular_name_of, BulkLoader, BulkLoaderSettings, Can, ImportSpec, LoaderError};
use super::bulk_loader_result::BulkLoaderResult;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\CsvBulkLoader";

/// A record of the CSV: column => value, in order
pub type Record = [(String, PhpValue)];

/// a relation callback: `($obj, $val, $record)` → the related record (None or a new one: an empty record of
/// the has_one class is created)
pub type RelationFn = Rc<dyn Fn(&DataStore, &mut DataObject, &PhpValue, &Record) -> Result<Option<DataObject>, LoaderError>>;
/// a `->method` of the column map: `($obj, $val, $record)`
pub type ColumnFn = Rc<dyn Fn(&DataStore, &mut DataObject, &PhpValue, &Record) -> Result<(), LoaderError>>;
/// a duplicate check callback: `($record[$fieldName], $record)` → the existing record
pub type DuplicateFn = Rc<dyn Fn(&DataStore, &PhpValue, &Record) -> Result<Option<DataObject>, LoaderError>>;

/// `$relationCallbacks[$column]`: `relationname` and the `callback`
#[derive(Clone)]
pub struct RelationCallback {
    /// `relationname`: the relation the callback's record is set on
    pub relation_name: String,
    /// `callback`: finds or creates the related record
    pub callback: RelationFn,
}

/// A value of `$duplicateChecks`
#[derive(Clone)]
pub enum DuplicateCheck {
    /// the column whose value finds a record by the same field
    Field(String),
    /// `['callback' => …]` (None: the method exists on neither the importer nor the class)
    Callback(String, Option<DuplicateFn>),
}

#[derive(Clone)]
/// `CsvBulkLoader`: the CSV importer
pub struct CsvBulkLoader {
    /// the BulkLoader properties (the PHP parent class)
    pub bulk: BulkLoaderSettings,
    /// `$delimiter` (`,`)
    pub delimiter: char,
    /// `$enclosure` (`"`)
    pub enclosure: char,
    /// `$hasHeaderRow`
    pub has_header_row: bool,
    /// `$columnMap`: CSV column => field (`->method` calls the column callback of that name, None ignores
    /// the column)
    pub column_map: Vec<(String, Option<String>)>,
    /// the importer methods of `->method` column maps by name
    pub column_callbacks: Vec<(String, ColumnFn)>,
    /// `$relationCallbacks`
    pub relation_callbacks: Vec<(String, RelationCallback)>,
    /// `$duplicateChecks`: field name => check
    pub duplicate_checks: Vec<(String, DuplicateCheck)>,
    /// getImportSpec(): the database fields and the relations (has_one, has_many, many_many) of the class
    pub spec_db: &'static [(&'static str, &'static str)],
    /// the class's own field labels for getImportSpec(): (field, translation key, default label)
    pub spec_labels: &'static [(&'static str, &'static str, &'static str)],
    /// the relations of the class for getImportSpec(): (relation, class)
    pub spec_relations: Vec<(&'static str, &'static str)>,
}

fn get<'a>(record: &'a Record, key: &str) -> Option<&'a PhpValue> {
    record.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

impl CsvBulkLoader {
    /// A loader of `object_class` with the PHP defaults (`,` delimiter, `"` enclosure, header row)
    pub fn new(object_class: &str) -> CsvBulkLoader {
        CsvBulkLoader {
            bulk: BulkLoaderSettings::new(object_class),
            delimiter: ',',
            enclosure: '"',
            has_header_row: true,
            column_map: vec![],
            column_callbacks: vec![],
            relation_callbacks: vec![],
            duplicate_checks: vec![("ID".into(), DuplicateCheck::Field("ID".into()))],
            spec_db: &[],
            spec_labels: &[],
            spec_relations: vec![],
        }
    }

    /// processAll() with the given processRecord()
    pub fn process_all_with(&self, this: &dyn BulkLoader, ds: &DataStore, t: &Translator, filepath: &str, data: &[u8], preview: bool) -> Result<(BulkLoaderResult, String), LoaderError> {
        let mut result = BulkLoaderResult::new();
        let mut output = String::new();
        let rows = self.read_rows(data);
        let outcome = rows.and_then(|rows| {
            for row in rows {
                this.process_record(ds, t, &row, &mut result, preview)?;
            }
            Ok(())
        });
        match outcome {
            Ok(()) => {}
            Err(LoaderError::Http(code, message)) => return Err(LoaderError::Http(code, message)),
            Err(LoaderError::Exception(message)) => {
                let mut failed = format!("Failed to parse {filepath}");
                if self.bulk.is_dev {
                    failed = format!("{failed} because {message}");
                }
                output.push_str(&failed);
                output.push('\n');
            }
        }
        Ok((result, output))
    }

    /// getNormalisedColumnMap(): `->method` maps to the column itself, null to `_ignore_<column>`
    pub fn get_normalised_column_map(&self) -> Vec<(String, String)> {
        self.column_map
            .iter()
            .map(|(column, new)| match new {
                Some(n) if n.starts_with("->") => (column.clone(), column.clone()),
                None => (column.clone(), format!("_ignore_{column}")),
                Some(n) => (column.clone(), n.clone()),
            })
            .collect()
    }

    /// the remapper: renamed columns move to the end under their new name, ignored ones are dropped
    fn remap(header_map: &[(String, String)], mut row: Vec<(String, PhpValue)>) -> Vec<(String, PhpValue)> {
        for (column, renamed) in header_map {
            if column == renamed {
                continue;
            }
            if let Some(pos) = row.iter().position(|(k, _)| k == column) {
                let (_, v) = row.remove(pos);
                if !renamed.starts_with("_ignore_") {
                    match row.iter_mut().find(|(k, _)| k == renamed) {
                        Some(e) => e.1 = v,
                        None => row.push((renamed.clone(), v)),
                    }
                }
            }
        }
        row
    }

    /// Reader::from($filepath), skipInputBOM(), setHeaderOffset(0), the remapper: the records combined with
    /// the header row (a short record padded with null, a long one cut), empty lines skipped; without a
    /// header row the column map is an invalid header mapper
    fn read_rows(&self, data: &[u8]) -> Result<Vec<Vec<(String, PhpValue)>>, LoaderError> {
        let text = String::from_utf8_lossy(data);
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
        let mut records = parse_csv(text, self.delimiter, self.enclosure).into_iter().map(|r| r.into_iter().map(tab_extract).collect::<Vec<_>>());
        let header_map = self.get_normalised_column_map();
        let header: Vec<String> = if self.has_header_row {
            let Some(header) = records.next() else { return Ok(vec![]) };
            header.into_iter().map(|h| h.unwrap_or_default()).collect()
        } else if !self.column_map.is_empty() {
            // getRecords($headerMap): a header with string keys is a mapper of offsets
            return Err(LoaderError::Exception("The header mapper indexes should only contain positive integer or 0.".into()));
        } else {
            return Ok(vec![]);
        };
        for (i, h) in header.iter().enumerate() {
            if header[..i].contains(h) {
                return Err(LoaderError::Exception("The header record contains duplicate column names.".into()));
            }
        }
        Ok(records
            .map(|r| {
                let row = header.iter().enumerate().map(|(i, h)| (h.clone(), r.get(i).cloned().flatten().map(PhpValue::Str).unwrap_or(PhpValue::Null))).collect();
                if self.column_map.is_empty() {
                    row
                } else {
                    Self::remap(&header_map, row)
                }
            })
            .collect())
    }

    fn forbidden(t: &Translator, key: &str, default: &str, class: &str) -> LoaderError {
        let message = t.t(&format!("{}.{key}", bulk_loader::CLASS), default, &[("type", singular_name_of(t, class))]);
        LoaderError::Http(403, message)
    }

    /// CsvBulkLoader::processRecord()
    pub fn process_record_base(&self, ds: &DataStore, t: &Translator, record: &Record, results: &mut BulkLoaderResult, preview: bool) -> Result<i64, LoaderError> {
        let s = &self.bulk;
        // find existing object, or create new one
        let existing = self.find_existing_object(ds, record)?;
        let already_exists = existing.is_some();
        // If we can't edit the existing object, bail early.
        if let Some(e) = &existing {
            if s.check_permissions && !preview && !s.can(ds, e, Can::Edit) {
                return Err(Self::forbidden(t, "CANNOT_EDIT", "Not allowed to edit '{type}' records", e.class()));
            }
        }
        let mut obj = match existing {
            Some(e) => e,
            None => DataObject::create(ds, &s.object_class),
        };
        // If we can't create a new record, bail out early.
        if s.check_permissions && !preview && !already_exists && !s.can(ds, &obj, Can::Create) {
            return Err(Self::forbidden(t, "CANNOT_CREATE", "Not allowed to create '{type}' records", obj.class()));
        }
        // first run: find/create any relations and store them on the object
        // we can't combine runs, as other columns might rely on the relation being present
        for (field_name, val) in record {
            // don't bother querying of value is not set
            if is_null_value(val) {
                continue;
            }
            if let Some((_, rc)) = self.relation_callbacks.iter().find(|(k, _)| k == field_name) {
                // trigger custom search method for finding a relation based on the given value
                // and write it back to the relation (or create a new object)
                let relation_name = rc.relation_name.as_str();
                let mut relation_obj = (rc.callback)(ds, &mut obj, val, record)?.filter(|r| r.is_in_db());
                if relation_obj.is_none() {
                    let relation_class = DataObjectSchema::has_one_component(obj.class(), relation_name)
                        .ok_or_else(|| LoaderError::Exception(format!("Class '' not found for relation {relation_name}")))?;
                    let mut r = DataObject::create(ds, &relation_class);
                    //write if we aren't previewing
                    if !preview {
                        if s.check_permissions && !s.can(ds, &r, Can::Create) {
                            return Err(Self::forbidden(t, "CANNOT_CREATE", "Not allowed to create '{type}' records", &relation_class));
                        }
                        r.write(ds)?;
                    }
                    relation_obj = Some(r);
                }
                let id = relation_obj.map(|r| r.id()).unwrap_or(0);
                obj.set(ds, &format!("{relation_name}ID"), PhpValue::Int(id));
                //write if we are not previewing
                if !preview {
                    obj.write(ds)?;
                }
            } else if field_name.contains('.') {
                // we have a relation column with dot notation
                let relation_name = field_name.split('.').next().unwrap_or("");
                // always gives us an component (either empty or existing)
                let mut relation_obj = self.component(ds, &obj, relation_name)?;
                if !preview {
                    if s.check_permissions && !s.can(ds, &relation_obj, Can::Edit) {
                        return Err(Self::forbidden(t, "CANNOT_EDIT", "Not allowed to edit '{type}' records", relation_obj.class()));
                    }
                    relation_obj.write(ds)?;
                }
                obj.set(ds, &format!("{relation_name}ID"), PhpValue::Int(relation_obj.id()));
                //write if we are not previewing
                if !preview {
                    obj.write(ds)?;
                }
            }
        }
        // second run: save data
        if !preview {
            for (field_name, val) in record {
                // look up the mapping to see if this needs to map to callback
                let mapped = self.column_map.iter().find(|(k, _)| k == field_name).and_then(|(_, v)| v.as_deref());
                if let Some(func_name) = mapped.and_then(|m| m.strip_prefix("->")) {
                    let callback = self.column_callbacks.iter().find(|(n, _)| n.eq_ignore_ascii_case(func_name)).map(|(_, c)| c.clone());
                    match callback {
                        Some(c) => c(ds, &mut obj, val, record)?,
                        None => return Err(LoaderError::Exception(format!("Call to undefined method {CLASS}::{func_name}()"))),
                    }
                } else {
                    self.update(ds, &mut obj, field_name, val.clone())?;
                }
            }
        }
        // write record
        if !preview {
            obj.write(ds)?;
        }
        // save to results: updated regardless of isChanged
        if already_exists {
            results.add_updated(obj.id(), obj.class(), "");
        } else {
            results.add_created(obj.id(), obj.class(), "");
        }
        Ok(obj.id())
    }

    /// getComponent($name) of a has_one: the record, else a new empty one of the class
    fn component(&self, ds: &DataStore, obj: &DataObject, relation_name: &str) -> Result<DataObject, LoaderError> {
        let Some(class) = DataObjectSchema::has_one_component(obj.class(), relation_name) else {
            return Err(LoaderError::Exception(format!("{} has no component {relation_name}", obj.class())));
        };
        Ok(match obj.get_component(ds, relation_name)? {
            Some(c) => c,
            None => DataObject::create(ds, &class),
        })
    }

    /// DataObject::update([$fieldName => $val]): a dotted name sets the field of the (written) has_one
    /// record and links it
    fn update(&self, ds: &DataStore, obj: &mut DataObject, key: &str, value: PhpValue) -> Result<(), LoaderError> {
        if !key.contains('.') {
            obj.set(ds, key, value);
            return Ok(());
        }
        let mut relations: Vec<&str> = key.split('.').collect();
        let field_name = relations.pop().unwrap_or("");
        let n = relations.len();
        // the chain of related records: [this, rel1, rel2, …]
        let mut chain: Vec<DataObject> = vec![];
        let mut relation = "";
        for (i, rel) in relations.iter().enumerate() {
            relation = rel;
            let parent = chain.last().unwrap_or(obj);
            if DataObjectSchema::has_one_component(parent.class(), rel).is_none() {
                // DataObject::update(): Can't traverse relationship (a notice), then the warning of the key
                return Err(LoaderError::Exception(format!("Couldn't follow dot syntax '{key}' on '{}' object", obj.class())));
            }
            let mut rel_obj = self.component(ds, parent, rel)?;
            // If the intermediate relationship objects haven't been created, then write them
            if (i < n - 1 && rel_obj.id() == 0) || (rel_obj.id() == 0 && i > 0) {
                rel_obj.write(ds)?;
                let related_field = format!("{rel}ID");
                match chain.last_mut() {
                    Some(p) => {
                        p.set(ds, &related_field, PhpValue::Int(rel_obj.id()));
                        p.write(ds)?;
                    }
                    None => {
                        obj.set(ds, &related_field, PhpValue::Int(rel_obj.id()));
                        obj.write(ds)?;
                    }
                }
            }
            chain.push(rel_obj);
        }
        if let Some(mut rel_obj) = chain.pop() {
            rel_obj.set(ds, field_name, value);
            rel_obj.write(ds)?;
            obj.set(ds, &format!("{relation}ID"), PhpValue::Int(rel_obj.id()));
        }
        Ok(())
    }

    /// findExistingObject(): the first record matching a non-empty duplicate check column, or found by a
    /// duplicate check callback
    pub fn find_existing_object(&self, ds: &DataStore, record: &Record) -> Result<Option<DataObject>, LoaderError> {
        for (field_name, check) in &self.duplicate_checks {
            match check {
                DuplicateCheck::Field(column) => {
                    // Skip current duplicate check if field value is empty
                    let Some(value) = get(record, column).filter(|v| v.truthy()).cloned() else { continue };
                    // Check existing record with this value
                    if let Some(existing) = DataList::create(&self.bulk.object_class).filter(column, value).first(ds)? {
                        return Ok(Some(existing));
                    }
                }
                DuplicateCheck::Callback(name, callback) => {
                    let Some(callback) = callback else {
                        return Err(LoaderError::Exception(format!("CsvBulkLoader::processRecord(): {name} not found on importer or object class.")));
                    };
                    let value = get(record, field_name).cloned().unwrap_or(PhpValue::Null);
                    if let Some(existing) = callback(ds, &value, record)? {
                        return Ok(Some(existing));
                    }
                }
            }
        }
        Ok(None)
    }

    /// hasHeaderRow()
    pub fn has_header_row(&self) -> bool {
        self.has_header_row || !self.column_map.is_empty()
    }

    /// BulkLoader::getImportSpec()
    pub fn import_spec(&self, t: &Translator) -> ImportSpec {
        ImportSpec {
            fields: bulk_loader::db_field_labels(t, &self.bulk.object_class, self.spec_db, self.spec_labels),
            relations: self.spec_relations.iter().map(|(n, c)| (n.to_string(), c.to_string())).collect(),
        }
    }
}

impl BulkLoader for CsvBulkLoader {
    fn settings(&self) -> &BulkLoaderSettings {
        &self.bulk
    }
    fn settings_mut(&mut self) -> &mut BulkLoaderSettings {
        &mut self.bulk
    }
    fn process_all(&self, ds: &DataStore, t: &Translator, filepath: &str, data: &[u8], preview: bool) -> Result<(BulkLoaderResult, String), LoaderError> {
        self.process_all_with(self, ds, t, filepath, data, preview)
    }
    fn process_record(&self, ds: &DataStore, t: &Translator, record: &Record, results: &mut BulkLoaderResult, preview: bool) -> Result<i64, LoaderError> {
        self.process_record_base(ds, t, record, results, preview)
    }
    fn get_import_spec(&self, t: &Translator) -> ImportSpec {
        self.import_spec(t)
    }
}

/// [SS-2017-007] Ensure all cells with leading tab and then [@=+] have the tab removed on import
fn tab_extract(cell: Option<String>) -> Option<String> {
    let c = cell?;
    let rest = c.strip_prefix('\t');
    match rest {
        Some(r) if r.starts_with(['-', '@', '=', '+']) => Some(c.trim_start_matches('\t').to_string()),
        _ => Some(c),
    }
}

/// SplFileObject::fgetcsv() of each line (READ_AHEAD | SKIP_EMPTY): the cells of the non-empty records, a
/// quoted cell may span lines and doubles its enclosure; `None` is a missing cell
pub fn parse_csv(text: &str, delimiter: char, enclosure: char) -> Vec<Vec<Option<String>>> {
    let mut records = vec![];
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let n = chars.len();
    while i < n {
        // a line
        let mut record: Vec<Option<String>> = vec![];
        let line_start = i;
        loop {
            let mut cell = String::new();
            if i < n && chars[i] == enclosure {
                i += 1;
                loop {
                    if i >= n {
                        break;
                    }
                    if chars[i] == enclosure {
                        if i + 1 < n && chars[i + 1] == enclosure {
                            cell.push(enclosure);
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    cell.push(chars[i]);
                    i += 1;
                }
                // the rest up to the delimiter is kept
                while i < n && chars[i] != delimiter && chars[i] != '\n' && chars[i] != '\r' {
                    cell.push(chars[i]);
                    i += 1;
                }
            } else {
                while i < n && chars[i] != delimiter && chars[i] != '\n' && chars[i] != '\r' {
                    cell.push(chars[i]);
                    i += 1;
                }
            }
            record.push(Some(cell));
            if i < n && chars[i] == delimiter {
                i += 1;
                continue;
            }
            break;
        }
        // end of line
        if i < n && chars[i] == '\r' {
            i += 1;
        }
        if i < n && chars[i] == '\n' {
            i += 1;
        }
        let empty = record.len() == 1 && record[0].as_deref() == Some("") && !chars[line_start..i].contains(&enclosure);
        if !empty {
            records.push(record);
        }
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_records() {
        let r = parse_csv("a,b\r\n\"x \"\"y\"\"\",\"1\n2\"\n\nlast,\n", ',', '"');
        assert_eq!(r.len(), 3);
        assert_eq!(r[1], vec![Some("x \"y\"".to_string()), Some("1\n2".to_string())]);
        assert_eq!(r[2], vec![Some("last".to_string()), Some(String::new())]);
        assert_eq!(tab_extract(Some("\t=1".into())), Some("=1".into()));
        assert_eq!(tab_extract(Some("\tx".into())), Some("\tx".into()));
    }

    /// the scenario of scratch csv.php (PHP CsvBulkLoader on a copy of the DB): prints what PHP prints
    #[test]
    #[ignore]
    fn csv_import_dump() {
        use crate::security::group;
        let _lock = crate::core::config::config::Config::test_lock();
        let db = std::env::var("SS_DATABASE_NAME").unwrap_or_else(|_| "ss_rust_wt5_csvr".into());
        let dir = std::env::var("CSV_DIR").unwrap();
        let cfg = crate::orm::DbConfig { host: "127.0.0.1".into(), port: 3306, user: "root".into(), pass: "root".into(), name: db };
        let pool = crate::orm::pool(&cfg, 2);
        let ds = DataStore::new(pool.get_conn().unwrap(), std::path::PathBuf::from("."));
        let t = Translator::load("en", &[]);
        let dump = |r: Result<(BulkLoaderResult, String), LoaderError>| {
            let (r, out) = match r {
                Ok(x) => x,
                Err(LoaderError::Http(c, m)) => panic!("{c} {m}"),
                Err(LoaderError::Exception(m)) => panic!("{m}"),
            };
            print!("{out}");
            println!("created={} updated={}", r.created_count(), r.updated_count());
            for g in DataList::create(group::CLASS).filter_by(&[("ID:GreaterThan", PhpValue::Int(3))]).unwrap().sort("ID", "ASC").to_vec(&ds).unwrap() {
                let f = |n: &str| g.get_field(n).to_php_string();
                println!("{}|{}|{}|{}|{}", g.id(), f("Title"), f("Code"), f("Description"), f("ParentID"));
            }
        };
        let by_code: Rc<dyn Fn(&DataStore, &str) -> Option<DataObject>> = Rc::new(|ds, code| DataList::create(group::CLASS).filter("Code", PhpValue::Str(code.into())).first(ds).unwrap());
        let l2 = |hdr: bool| {
            let mut l = CsvBulkLoader::new(group::CLASS);
            l.bulk.is_dev = true;
            l.has_header_row = hdr;
            l.column_map = vec![("Title".into(), Some("Title".into())), ("Code".into(), Some("Code".into())), ("ParentCode".into(), Some("ParentCode".into())), ("Desc".into(), Some("->setDesc".into()))];
            let b = by_code.clone();
            l.relation_callbacks = vec![("ParentCode".into(), RelationCallback { relation_name: "Parent".into(), callback: Rc::new(move |ds, _, v, _| Ok(b(ds, &v.to_php_string()))) })];
            l.column_callbacks = vec![("setDesc".into(), Rc::new(|ds, o, v, _| {
                o.set(ds, "Description", PhpValue::Str(format!("cb:{}", v.to_php_string())));
                Ok(())
            }))];
            let b = by_code.clone();
            let cb: DuplicateFn = Rc::new(move |ds, v, _| Ok(b(ds, &v.to_php_string())));
            l.duplicate_checks = vec![("Code".into(), DuplicateCheck::Callback("byCode".into(), Some(cb)))];
            l
        };
        let csvb = std::fs::read(format!("{dir}/csvb.csv")).unwrap();
        let csv1 = std::fs::read(format!("{dir}/csv1.csv")).unwrap();
        let pb = format!("{dir}/csvb.csv");
        let p1 = format!("{dir}/csv1.csv");
        println!("== previewB");
        dump(l2(true).preview(&ds, &t, &pb, &csvb));
        println!("== loadB");
        dump(l2(true).load(&ds, &t, &pb, &csvb));
        println!("== loadB-nohdr");
        dump(l2(false).load(&ds, &t, &pb, &csvb));
        let mut l = CsvBulkLoader::new(group::CLASS);
        l.bulk.is_dev = true;
        l.column_map = vec![("Name".into(), Some("Title".into())), ("Code".into(), Some("Code".into())), ("Parent.Title".into(), Some("Parent.Title".into())), ("Ignore".into(), None), ("Description".into(), Some("Description".into()))];
        l.duplicate_checks = vec![("Code".into(), DuplicateCheck::Field("Code".into()))];
        println!("== previewA");
        dump(l.preview(&ds, &t, &p1, &csv1));
        println!("== loadA");
        dump(l.load(&ds, &t, &p1, &csv1));
    }
}
