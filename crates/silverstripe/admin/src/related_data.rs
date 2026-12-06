//! `SilverStripe\ORM\RelatedData\StandardRelatedDataService` – `DataObject::findAllRelatedData()`: the records
//! that relate to a record through has_one, many_many (and through), reverse has_one and reverse many_many
//! relations, in the order PHP finds them (the record's own relations, then every DataObject class in
//! config order).
//!
//! Kept beside UsedOnTable (its only caller) rather than in `framework::orm`. The many_many through relations
//! every DataObject class gets from an extension (`LinkTracking` of SiteTreeLinkTracking, `FileTracking` of
//! FileLinkTracking) are not in the schema metadata: the modules register them (`register_through()`).

use std::sync::RwLock;

use framework::orm::data_object::DataObject;
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;

const DATA_OBJECT: &str = "SilverStripe\\ORM\\DataObject";

/// A many_many through relation of every DataObject class: `[through => ..., from => Parent, to => ...]`
/// whose `from` has_one is polymorphic (`Parent` => DataObject, with `ParentClass`)
#[derive(Clone, Copy)]
pub struct Through {
    /// The relation name of the many_many.
    pub component: &'static str,
    /// the through class (its table)
    pub through_class: &'static str,
    /// the `to` has_one of the through class
    pub to: &'static str,
    /// the class of the `to` has_one
    pub to_class: &'static str,
}

static THROUGH: RwLock<Vec<Through>> = RwLock::new(Vec::new());

/// Register a many_many through relation an extension adds to every DataObject class
pub fn register_through(t: Through) {
    let mut r = THROUGH.write().unwrap();
    if !r.iter().any(|x| x.component == t.component) {
        r.push(t);
    }
}

fn throughs() -> Vec<Through> {
    THROUGH.read().unwrap().clone()
}

/// `$record instanceof $class`
fn instance_of(record_class: &str, class: &str) -> bool {
    class == DATA_OBJECT || DataObjectSchema::ancestry(record_class).iter().any(|c| c == class)
}

/// `DataObject::hasOne()`: the has_ones of the class and its ancestors
fn has_one(class: &str) -> Vec<(String, String)> {
    DataObjectSchema::ancestry(class).iter().flat_map(|c| DataObjectSchema::has_one_uninherited(c)).collect()
}

/// A many_many of `manyMany()`: a through relation or a plain (or belongs_many_many) relation
enum ManyMany {
    Through(Through),
    Plain(String, String),
}

/// `DataObject::manyMany()`: the through relations of the extensions first, then the many_many and
/// belongs_many_many of the class and its ancestors
fn many_many(class: &str) -> Vec<ManyMany> {
    let mut out: Vec<ManyMany> = throughs().into_iter().map(ManyMany::Through).collect();
    for c in DataObjectSchema::ancestry(class) {
        for (n, to) in DataObjectSchema::many_many_uninherited(&c) {
            out.push(ManyMany::Plain(n, to));
        }
        if let Some(spec) = DataObjectSchema::spec(&c) {
            for (n, to) in spec.belongs_many_many {
                out.push(ManyMany::Plain(n.to_string(), to.to_string()));
            }
        }
    }
    out
}

struct Service<'a> {
    ds: &'a DataStore,
    query_idens: Vec<String>,
    /// `$classIDs`: class => IDs, in insertion order
    class_ids: Vec<(String, Vec<i64>)>,
    through_classes: Vec<String>,
}

impl Service<'_> {
    fn add(&mut self, class: &str, id: i64) {
        match self.class_ids.iter_mut().find(|(c, _)| c == class) {
            Some((_, ids)) => ids.push(id),
            None => self.class_ids.push((class.to_string(), vec![id])),
        }
    }

    fn select(&self, sql: &str, params: &[PhpValue]) -> Option<Vec<Vec<(String, PhpValue)>>> {
        // a missing table (ClassInfo::hasTable() false) finds nothing
        self.ds.prepared(sql, params).ok()
    }

    /// addResultsToClassIDs()
    fn add_results(&mut self, rows: Option<Vec<Vec<(String, PhpValue)>>>, class: &str) {
        let Some(rows) = rows else { return };
        for row in rows {
            let field = |n: &str| row.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
            if row.len() == 2 {
                if let (Some(pc), Some(pid)) = (field("ParentClass"), field("ParentID")) {
                    if !pc.is_null() && !pid.is_null() {
                        self.add(&pc.to_php_string(), pid.to_int());
                        continue;
                    }
                }
            }
            if class == DATA_OBJECT {
                continue;
            }
            for (_, v) in &row {
                self.add(class, v.to_int());
            }
        }
    }

    /// findTableNameContainingComponentIDField()
    fn table_with_field(class: &str, field: &str) -> Option<String> {
        DataObjectSchema::ancestry(class)
            .iter()
            .rev()
            .find(|c| DataObjectSchema::field_spec_uninherited(c, field).is_some())
            .map(|c| DataObjectSchema::table_name(c))
    }

    /// addRelatedHasOnes()
    fn related_has_ones(&mut self, record: &DataObject) {
        for (component, component_class) in has_one(record.class()) {
            let id_field = format!("{component}ID");
            let Some(table) = Self::table_with_field(record.class(), &id_field) else { continue };
            let mut select = format!("\"{id_field}\"");
            let mut sql_where = format!("\"ID\" = {} AND \"{id_field}\" > 0", record.id());
            if id_field == "ParentID" && !record.get_str("ParentClass").is_empty() {
                select.push_str(", \"ParentClass\"");
            }
            if instance_of(record.class(), &component_class) {
                sql_where.push_str(&format!(" AND \"{id_field}\" != {}", record.id()));
            }
            let rows = self.select(&format!("SELECT {select} FROM \"{table}\" WHERE {sql_where}"), &[]);
            self.add_results(rows, &component_class);
        }
    }

    /// updateComponentClass(): the `to` class of a through relation (the through class is noted)
    fn component_class(&mut self, m: &ManyMany) -> String {
        match m {
            ManyMany::Through(t) => {
                if !self.through_classes.iter().any(|c| c == t.through_class) {
                    self.through_classes.push(t.through_class.to_string());
                }
                t.to_class.to_string()
            }
            ManyMany::Plain(_, to) => to.clone(),
        }
    }

    /// addRelatedManyManys()
    fn related_many_manys(&mut self, record: &DataObject) {
        for m in many_many(record.class()) {
            let component_class = self.component_class(&m);
            if component_class.contains('.') || instance_of(record.class(), &component_class) {
                continue;
            }
            let rows = self.many_many_results(record, record.class(), &m, false);
            self.add_results(rows, &component_class);
        }
    }

    /// fetchManyManyResults()
    fn many_many_results(&mut self, record: &DataObject, class: &str, m: &ManyMany, reverse: bool) -> Option<Vec<Vec<(String, PhpValue)>>> {
        let (join, parent_field, child_field, through) = match m {
            // deriveJoinTableName(): the table of the through class (none: no results)
            ManyMany::Through(t) if !DataObjectSchema::class_has_table(t.through_class) => return None,
            ManyMany::Through(t) => (DataObjectSchema::table_name(t.through_class), "ParentID".to_string(), format!("{}ID", t.to), true),
            ManyMany::Plain(name, _) => {
                let c = DataObjectSchema::many_many_component(class, name)?;
                (c.join, c.parent_field, c.child_field, false)
            }
        };
        let select_field = if reverse { &parent_field } else { &child_field };
        let where_field = if reverse { &child_field } else { &parent_field };
        let mut select_fields = vec![select_field.clone()];
        // the polymorphic `Parent` of a through class: only the reverse relation can be followed
        if through && parent_field == "ParentID" {
            select_fields.push("ParentClass".into());
            if !reverse {
                return None;
            }
        }
        let iden = [select_fields.join("-"), join.clone(), where_field.clone(), record.id().to_string()].join("-");
        if self.query_idens.contains(&iden) {
            return None;
        }
        self.query_idens.push(iden);
        let select = select_fields.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(", ");
        self.select(&format!("SELECT {select} FROM \"{join}\" WHERE \"{where_field}\" = {}", record.id()), &[])
    }

    /// addRelatedReverseHasOnes()
    fn related_reverse_has_ones(&mut self, record: &DataObject, class: &str) {
        for (component, component_class) in has_one(class) {
            if !instance_of(record.class(), &component_class) || !DataObjectSchema::class_has_table(class) {
                continue;
            }
            let id_field = format!("{component}ID");
            if DataObjectSchema::field_spec_uninherited(class, &id_field).is_none() {
                continue;
            }
            let table = DataObjectSchema::table_name(class);
            let mut sql = format!("SELECT \"ID\" FROM \"{table}\" WHERE \"{id_field}\" = {}", record.id());
            let mut params = vec![];
            if DataObjectSchema::has_one_component(class, &component).as_deref() == Some(DATA_OBJECT) {
                sql.push_str(&format!(" AND \"{component}Class\" = ?"));
                params.push(PhpValue::str(record.class()));
            }
            let rows = self.select(&sql, &params);
            self.add_results(rows, class);
        }
    }

    /// addRelatedReverseManyManys()
    fn related_reverse_many_manys(&mut self, record: &DataObject, class: &str) {
        for m in many_many(class) {
            let component_class = self.component_class(&m);
            if !instance_of(record.class(), &component_class) || component_class.contains('.') {
                continue;
            }
            let rows = self.many_many_results(record, class, &m, true);
            self.add_results(rows, class);
        }
    }
}

/// `DataObject::findAllRelatedData($excludedClasses)` (StandardRelatedDataService::findAll())
pub fn find_all(ds: &DataStore, record: &DataObject, excluded_classes: &[String]) -> Vec<DataObject> {
    if !record.exists() {
        return vec![];
    }
    let mut s = Service { ds, query_idens: vec![], class_ids: vec![], through_classes: vec![] };
    s.related_has_ones(record);
    s.related_many_manys(record);
    for class in DataObjectSchema::registered_classes() {
        s.related_reverse_has_ones(record, class);
        s.related_reverse_many_manys(record, class);
    }
    // removeClasses()
    let through = s.through_classes.clone();
    s.class_ids.retain(|(c, _)| !through.contains(c) && !excluded_classes.contains(c));
    // fetchClassObjs() + deriveList()
    let mut list = vec![];
    for (class, ids) in &s.class_ids {
        let mut objs: Vec<DataObject> = vec![];
        for id in ids {
            if let Some(obj) = objs.iter().find(|o| o.id() == *id) {
                list.push(obj.clone());
                continue;
            }
            if let Ok(Some(obj)) = DataObject::get_by_id(ds, class, *id) {
                objs.push(obj.clone());
                list.push(obj);
            }
        }
    }
    list
}
