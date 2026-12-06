//! `SilverStripe\ORM\EagerLoadedList` (framework/src/ORM/EagerLoadedList.php): the rows of a relation fetched by `DataList::eagerLoad()`, kept in
//! memory and filtered, sorted and limited like a DataList without running a query. Records are
//! created from the rows by the DataList of the relation (`createDataObject()`), with the eager loaded
//! data of their own nested relations.

use std::cell::RefCell;
use std::rc::Rc;

use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError, Record};
use crate::orm::data_object_schema::{DataObjectSchema, ManyManyComponent};
use crate::orm::filters::search_filter::{create_search_filter, php_cmp};
use crate::orm::relation_list::ForeignId;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// The `SilverStripe\ORM\EagerLoadedList` class name.
pub const EAGER_LOADED_LIST: &str = "SilverStripe\\ORM\\EagerLoadedList";
/// The `SilverStripe\ORM\DataList` class name.
pub const DATA_LIST: &str = "SilverStripe\\ORM\\DataList";
/// The `SilverStripe\ORM\HasManyList` class name.
pub const HAS_MANY_LIST: &str = "SilverStripe\\ORM\\HasManyList";
/// The `SilverStripe\ORM\ManyManyList` class name.
pub const MANY_MANY_LIST: &str = "SilverStripe\\ORM\\ManyManyList";
/// The `SilverStripe\ORM\ManyManyThroughList` class name.
pub const MANY_MANY_THROUGH_LIST: &str = "SilverStripe\\ORM\\ManyManyThroughList";

/// a value of `$eagerLoadedData`: the record of a has_one / belongs_to or the list of a has_many /
/// many_many (shared like PHP objects: nested relations are added to it after it is attached)
#[derive(Clone, Debug)]
pub enum EagerLoaded {
    /// a has_one / belongs_to record
    Record(Rc<RefCell<DataObject>>),
    /// a has_many / many_many list
    List(Rc<RefCell<EagerLoadedList>>),
}

impl EagerLoaded {
    /// A shared record.
    pub fn record(o: DataObject) -> EagerLoaded {
        EagerLoaded::Record(Rc::new(RefCell::new(o)))
    }

    /// A shared list.
    pub fn list(l: EagerLoadedList) -> EagerLoaded {
        EagerLoaded::List(Rc::new(RefCell::new(l)))
    }
}

/// the `$sort` of the list: columns and directions, or 'shuffle'
#[derive(Clone, Debug, PartialEq)]
enum Sort {
    Columns(Vec<(String, String)>),
    Shuffle,
}

/// many_many component of an eager loaded relation (DataObjectSchema::manyManyComponent() plus
/// `extraFields` and `joinClass`)
#[derive(Clone, Debug, Default)]
pub struct EagerManyManyComponent {
    /// the class declaring the relation
    pub parent_class: String,
    /// the related class
    pub child_class: String,
    /// the join table
    pub join: String,
    /// the join table's key of the owner
    pub parent_field: String,
    /// the join table's key of the related record
    pub child_field: String,
    /// `many_many_extraFields`: field name => spec
    pub extra_fields: Vec<(String, String)>,
    /// the `through` class (ManyManyThroughList), else None
    pub join_class: Option<String>,
}

impl EagerManyManyComponent {
    /// From `DataObjectSchema::manyManyComponent()`; for a through relation `join` becomes the join class's
    /// base table and `join_class` the join class.
    pub fn from_component(c: &ManyManyComponent, extra_fields: Vec<(String, String)>) -> Self {
        let through = c.relation_class.ends_with("ManyManyThroughList");
        EagerManyManyComponent {
            parent_class: c.parent_class.clone(),
            child_class: c.child_class.clone(),
            join: if through { DataObjectSchema::base_data_table(&c.join) } else { c.join.clone() },
            parent_field: c.parent_field.clone(),
            child_field: c.child_field.clone(),
            extra_fields,
            join_class: through.then(|| c.join.clone()),
        }
    }
}

/// `EagerLoadedList`: eager loaded relation rows of one class, queried in memory.
#[derive(Clone, Debug)]
pub struct EagerLoadedList {
    data_class: String,
    /// the class of the `$dataList` the records come from
    data_list_class: &'static str,
    foreign_id: Option<ForeignId>,
    /// `$rows`: the rows by ID, in the order they were added
    rows: Vec<(i64, Record)>,
    /// `$eagerLoadedData[$id][$relation]`
    eager_loaded_data: Vec<(i64, Vec<(String, EagerLoaded)>)>,
    extra_fields: Vec<(String, String)>,
    limit_offset: (Option<usize>, usize),
    sort: Sort,
    many_many_component: Option<EagerManyManyComponent>,
}

fn row_get<'a>(row: &'a Record, key: &str) -> Option<&'a PhpValue> {
    row.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// isValidForeignID()
fn is_valid_foreign_id(id: Option<&ForeignId>) -> bool {
    match id {
        Some(ForeignId::Many(ids)) => !ids.is_empty(),
        Some(ForeignId::One(id)) => *id >= 1,
        None => false,
    }
}

impl EagerLoadedList {
    /// __construct($dataClass, $dataListClass, $foreignID, $manyManyComponent)
    pub fn new(data_class: &str, data_list_class: &'static str, foreign_id: Option<ForeignId>, many_many_component: Option<EagerManyManyComponent>) -> Result<Self, String> {
        if ![DATA_LIST, HAS_MANY_LIST, MANY_MANY_LIST, MANY_MANY_THROUGH_LIST].contains(&data_list_class) {
            return Err("LogicException: $dataListClass must be an instanceof DataList".into());
        }
        // relation lists require a valid foreignID or set of IDs
        if data_list_class != DATA_LIST && !is_valid_foreign_id(foreign_id.as_ref()) {
            return Err("InvalidArgumentException: $foreignID must be a valid ID for eager loaded relation lists".into());
        }
        let extra_fields = many_many_component.as_ref().map(|c| c.extra_fields.clone()).unwrap_or_default();
        Ok(EagerLoadedList {
            data_class: data_class.into(),
            data_list_class,
            foreign_id,
            rows: vec![],
            eager_loaded_data: vec![],
            extra_fields,
            limit_offset: (None, 0),
            sort: Sort::Columns(vec![]),
            many_many_component,
        })
    }

    /// addEagerLoadedData($relation, $id, $data)
    pub fn add_eager_loaded_data(&mut self, relation: &str, id: i64, data: EagerLoaded) {
        let pos = match self.eager_loaded_data.iter().position(|(i, _)| *i == id) {
            Some(p) => p,
            None => {
                self.eager_loaded_data.push((id, vec![]));
                self.eager_loaded_data.len() - 1
            }
        };
        let rels = &mut self.eager_loaded_data[pos].1;
        match rels.iter_mut().find(|(r, _)| r == relation) {
            Some(e) => e.1 = data,
            None => rels.push((relation.to_string(), data)),
        }
    }

    /// dataClass()
    pub fn data_class(&self) -> &str {
        &self.data_class
    }

    /// getRows()
    pub fn get_rows(&self) -> Vec<Record> {
        self.rows.iter().map(|(_, r)| r.clone()).collect()
    }

    /// setByIDList()
    pub fn set_by_id_list(&self) -> Result<(), String> {
        Err("BadMethodCallException: Can't set the ComponentSet on an EagerLoadedList".into())
    }

    /// forForeignID()
    pub fn for_foreign_id(&self) -> Result<(), String> {
        Err("BadMethodCallException: Can't change the foreign ID for an EagerLoadedList".into())
    }

    /// addRow($row): rows are kept by their ID
    pub fn add_row(&mut self, row: Record) -> Result<(), String> {
        let id = match row_get(&row, "ID") {
            None | Some(PhpValue::Null) | Some(PhpValue::Array(_)) => None,
            Some(PhpValue::Str(s)) if s.is_empty() => None,
            Some(v) => Some(v.to_int()),
        };
        let Some(id) = id else { return Err("InvalidArgumentException: $row must have a valid ID".into()) };
        match self.rows.iter_mut().find(|(i, _)| *i == id) {
            Some(r) => r.1 = row,
            None => self.rows.push((id, row)),
        }
        Ok(())
    }

    /// addRows($rows)
    pub fn add_rows(&mut self, rows: Vec<Record>) -> Result<(), String> {
        for row in rows {
            self.add_row(row)?;
        }
        Ok(())
    }

    /// add()
    pub fn add(&self) -> Result<(), String> {
        Err("BadMethodCallException: Cannot add a DataObject record to EagerLoadedList. Use addRow() to add database rows.".into())
    }

    /// remove($item)
    pub fn remove(&mut self, item: &DataObject) -> Result<(), String> {
        if !DataObjectSchema::ancestry(item.class()).iter().any(|c| *c == self.data_class) {
            return Err(format!("InvalidArgumentException: Item must be an instance of {}", self.data_class));
        }
        let id = item.id();
        self.rows.retain(|(i, _)| *i != id);
        Ok(())
    }

    /// iterate the list (getIterator())
    pub fn to_vec(&self) -> Vec<DataObject> {
        self.get_finalised_rows().into_iter().map(|(_, r)| self.create_data_object(r)).collect()
    }

    /// toNestedArray()
    pub fn to_nested_array(&self) -> Vec<Record> {
        self.to_vec().into_iter().map(|o| o.record().clone()).collect()
    }

    /// first()
    pub fn first(&self) -> Option<DataObject> {
        let rows = self.get_finalised_rows();
        let (id, _) = rows.first()?;
        self.by_id(*id)
    }

    /// last()
    pub fn last(&self) -> Option<DataObject> {
        let rows = self.get_finalised_rows();
        let (id, _) = rows.last()?;
        self.by_id(*id)
    }

    /// map($keyField, $titleField)->toArray()
    pub fn map(&self, key: &str, title: &str) -> Vec<(String, PhpValue)> {
        let mut out: Vec<(String, PhpValue)> = vec![];
        for o in self.to_vec() {
            let k = o.get_field(key).to_php_string();
            let v = o.get_field(title);
            match out.iter_mut().find(|(e, _)| *e == k) {
                Some(e) => e.1 = v,
                None => out.push((k, v)),
            }
        }
        out
    }

    /// column($colName)
    pub fn column(&self, col_name: &str) -> Result<Vec<PhpValue>, String> {
        let rows = self.get_finalised_rows();
        if rows.is_empty() {
            return Ok(vec![]);
        }
        if col_name == "id" {
            return Ok(rows.iter().map(|(id, _)| PhpValue::Int(*id)).collect());
        }
        // Don't allow non-existent columns - see DataQuery::column()
        if row_get(&rows[0].1, col_name).is_none() {
            return Err(format!("InvalidArgumentException: Invalid column name {col_name}"));
        }
        // array_column() skips rows without the column
        Ok(rows.iter().filter_map(|(_, r)| row_get(r, col_name).cloned()).collect())
    }

    /// columnUnique($colName): array_unique() compares the string values
    pub fn column_unique(&self, col_name: &str) -> Result<Vec<PhpValue>, String> {
        let mut out: Vec<PhpValue> = vec![];
        for v in self.column(col_name)? {
            if !out.iter().any(|o| o.to_php_string() == v.to_php_string()) {
                out.push(v);
            }
        }
        Ok(out)
    }

    /// each($callback)
    pub fn each(&self, mut callback: impl FnMut(&DataObject)) {
        for o in self.to_vec() {
            callback(&o);
        }
    }

    /// offsetExists($key)
    pub fn offset_exists(&self, key: i64) -> Result<bool, String> {
        let count = self.count() as i64;
        if count == 0 || key >= count {
            return Ok(false);
        }
        if key < 0 {
            return Err("InvalidArgumentException: $key can not be negative. -1 was provided.".into());
        }
        Ok(true)
    }

    /// offsetGet($key)
    pub fn offset_get(&self, key: usize) -> Option<DataObject> {
        self.limit(Some(1), key).ok()?.first()
    }

    /// count(): the number of records (within the limit)
    pub fn count(&self) -> usize {
        self.get_finalised_rows().len()
    }

    /// max($fieldName): PHP max() of the column
    pub fn max(&self, field: &str) -> Result<PhpValue, String> {
        let col = self.column(field)?;
        if col.is_empty() {
            return Err("ValueError: max(): Argument #1 ($value) must contain at least one element".into());
        }
        Ok(col.into_iter().reduce(|a, b| if php_cmp(&b, &a) == std::cmp::Ordering::Greater { b } else { a }).unwrap())
    }

    /// min($fieldName): PHP min() of the column
    pub fn min(&self, field: &str) -> Result<PhpValue, String> {
        let col = self.column(field)?;
        if col.is_empty() {
            return Err("ValueError: min(): Argument #1 ($value) must contain at least one element".into());
        }
        Ok(col.into_iter().reduce(|a, b| if php_cmp(&b, &a) == std::cmp::Ordering::Less { b } else { a }).unwrap())
    }

    /// the `$dataList` (for the foreign ID when set): avg() / sum() ask the database
    fn data_list_for_foreign_id(&self) -> Result<DataList, OrmError> {
        let ids: Vec<i64> = match &self.foreign_id {
            Some(ForeignId::One(i)) if *i != 0 => vec![*i],
            Some(ForeignId::Many(v)) => v.clone(),
            _ => vec![],
        };
        relation_data_list(&self.data_class, self.data_list_class, self.many_many_component.as_ref(), (!ids.is_empty()).then_some(&ids[..]))
    }

    /// avg($fieldName)
    pub fn avg(&self, ds: &DataStore, field: &str) -> Result<PhpValue, OrmError> {
        let ids: Vec<i64> = self.column("ID")?.iter().map(|v| v.to_int()).collect();
        self.data_list_for_foreign_id()?.by_ids(&ids).avg(ds, field)
    }

    /// sum($fieldName)
    pub fn sum(&self, ds: &DataStore, field: &str) -> Result<PhpValue, OrmError> {
        let ids: Vec<i64> = self.column("ID")?.iter().map(|v| v.to_int()).collect();
        self.data_list_for_foreign_id()?.by_ids(&ids).sum(ds, field)
    }

    /// exists(): the list has at least one record
    pub fn exists(&self) -> bool {
        self.count() != 0
    }

    /// canFilterBy($fieldName): the first row has the column
    pub fn can_filter_by(&self, field: &str) -> bool {
        self.rows.first().map(|(_, r)| row_get(r, field).is_some()).unwrap_or(false)
    }

    /// canSortBy($fieldName): same as `can_filter_by()`
    pub fn can_sort_by(&self, field: &str) -> bool {
        self.can_filter_by(field)
    }

    /// find($key, $value)
    pub fn find(&self, ds: Option<&DataStore>, key: &str, value: PhpValue) -> Result<Option<DataObject>, String> {
        Ok(self.filter(ds, &[(key, value)])?.first())
    }

    /// filter(): the rows every filter matches
    pub fn filter(&self, ds: Option<&DataStore>, filters: &[(&str, PhpValue)]) -> Result<EagerLoadedList, String> {
        let mut list = self.clone();
        list.rows = self.get_matches_from_args(ds, filters, false)?;
        Ok(list)
    }

    /// filterAny(): the rows any filter matches
    pub fn filter_any(&self, ds: Option<&DataStore>, filters: &[(&str, PhpValue)]) -> Result<EagerLoadedList, String> {
        let mut list = self.clone();
        list.rows = self.get_matches_from_args(ds, filters, true)?;
        Ok(list)
    }

    /// exclude()
    pub fn exclude(&self, ds: Option<&DataStore>, filters: &[(&str, PhpValue)]) -> Result<EagerLoadedList, String> {
        let remove = self.get_matches_from_args(ds, filters, false)?;
        let mut list = self.clone();
        list.rows.retain(|(id, _)| !remove.iter().any(|(r, _)| r == id));
        Ok(list)
    }

    /// excludeAny()
    pub fn exclude_any(&self, ds: Option<&DataStore>, filters: &[(&str, PhpValue)]) -> Result<EagerLoadedList, String> {
        let remove = self.get_matches_from_args(ds, filters, true)?;
        let mut list = self.clone();
        list.rows.retain(|(id, _)| !remove.iter().any(|(r, _)| r == id));
        Ok(list)
    }

    /// addFilter($filterArray)
    pub fn add_filter(&self, ds: Option<&DataStore>, filters: &[(&str, PhpValue)]) -> Result<EagerLoadedList, String> {
        let mut list = self.clone();
        list.rows = self.get_matches(ds, filters, false)?;
        Ok(list)
    }

    /// filterByList($list, $fieldToFilterBy, $fieldFromOtherList) with the values of the other list's column
    pub fn filter_by_list(&self, ds: Option<&DataStore>, list_class: Option<&str>, column_from_list: Vec<PhpValue>, field_to_filter_by: &str, field_from_other_list: &str) -> Result<EagerLoadedList, String> {
        self.filter_or_exclude_by_list(ds, list_class, column_from_list, field_to_filter_by, field_from_other_list, false)
    }

    /// excludeByList()
    pub fn exclude_by_list(&self, ds: Option<&DataStore>, list_class: Option<&str>, column_from_list: Vec<PhpValue>, field_to_filter_by: &str, field_from_other_list: &str) -> Result<EagerLoadedList, String> {
        self.filter_or_exclude_by_list(ds, list_class, column_from_list, field_to_filter_by, field_from_other_list, true)
    }

    /// filterOrExcludeByList(): `$list->columnUnique($fieldFromOtherList)` is passed in
    fn filter_or_exclude_by_list(&self, ds: Option<&DataStore>, list_class: Option<&str>, column_from_list: Vec<PhpValue>, field_to_filter_by: &str, field_from_other_list: &str, is_exclude: bool) -> Result<EagerLoadedList, String> {
        let is_a = |a: &str, b: Option<&str>| b.map(|b| DataObjectSchema::ancestry(a).iter().any(|c| c == b)).unwrap_or(false);
        if field_to_filter_by == "ID" && field_from_other_list == "ID" && !is_a(&self.data_class, list_class) && !list_class.map(|l| is_a(l, Some(&self.data_class))).unwrap_or(false) {
            return Err("InvalidArgumentException: If both columns are ID, the $list dataclass must be in the same class hierarchy as the dataclass in this list".into());
        }
        let filters = [(field_to_filter_by, PhpValue::list(column_from_list))];
        if is_exclude {
            self.exclude(ds, &filters)
        } else {
            self.filter(ds, &filters)
        }
    }

    /// subtract($list): `exclude('ID', $list->column('ID'))`
    pub fn subtract(&self, ds: Option<&DataStore>, list_class: &str, ids: Vec<PhpValue>) -> Result<EagerLoadedList, String> {
        if self.data_class != list_class {
            return Err("InvalidArgumentException: The list passed must have the same dataclass as this class".into());
        }
        self.exclude(ds, &[("ID", PhpValue::list(ids))])
    }

    /// normaliseFilterArgs(): each column must be one the rows have
    fn normalise_filter_args(&self, filters: &[(&str, PhpValue)]) -> Result<(), String> {
        for (column, _) in filters {
            if !self.can_filter_by(column.split(':').next().unwrap_or("")) {
                return Err(format!("InvalidArgumentException: Can't filter by column '{column}'"));
            }
        }
        Ok(())
    }

    /// getMatches($filters, $any)
    fn get_matches(&self, ds: Option<&DataStore>, filters: &[(&str, PhpValue)], any: bool) -> Result<Vec<(i64, Record)>, String> {
        let mut search_filters = vec![];
        for (key, value) in filters {
            search_filters.push(create_search_filter(key, value.clone())?);
        }
        let by_collation = ds.and_then(case_sensitive_by_collation);
        let mut matches = vec![];
        for (id, row) in &self.rows {
            let mut does_match = true;
            for ((column, value), filter) in filters.iter().zip(&search_filters) {
                // Throw exception for empty $value arrays to match ExactMatchFilter::manyFilter
                if matches!(value, PhpValue::Array(a) if a.is_empty()) {
                    return Err(format!("InvalidArgumentException: Cannot filter {column} against an empty set"));
                }
                let extracted = row_get(row, &standardise_column(&filter.full_name)).cloned().unwrap_or(PhpValue::Null);
                does_match = filter.matches(&extracted, by_collation)?;
                if !any && !does_match {
                    break;
                }
                if any && does_match {
                    break;
                }
            }
            if does_match {
                matches.push((*id, row.clone()));
            }
        }
        Ok(matches)
    }

    /// getMatchesFromArgs()
    fn get_matches_from_args(&self, ds: Option<&DataStore>, filters: &[(&str, PhpValue)], any: bool) -> Result<Vec<(i64, Record)>, String> {
        if self.rows.is_empty() {
            return Ok(vec![]);
        }
        self.normalise_filter_args(filters)?;
        self.get_matches(ds, filters, any)
    }

    /// filterByCallback($callback): an ArrayList of the records
    pub fn filter_by_callback(&self, callback: impl Fn(&DataObject, &EagerLoadedList) -> bool) -> Vec<DataObject> {
        self.to_vec().into_iter().filter(|o| callback(o, self)).collect()
    }

    /// byID($id)
    pub fn by_id(&self, id: i64) -> Option<DataObject> {
        let rows = self.get_finalised_rows();
        rows.into_iter().find(|(i, _)| *i == id).map(|(_, r)| self.create_data_object(r))
    }

    /// byIDs($ids): ArrayLib::filter_keys() keeps the order of the rows
    pub fn by_ids(&self, ids: &[i64]) -> EagerLoadedList {
        let mut list = self.clone();
        list.rows.retain(|(id, _)| ids.contains(id));
        list
    }

    /// sort(): no arguments keep the list, `None` resets the sort, `Some("Title DESC, ID")` or
    /// (column, direction) pairs replace it
    pub fn sort(&self, sort: Option<&str>) -> Result<EagerLoadedList, String> {
        let Some(sort) = sort else {
            let mut list = self.clone();
            list.sort = Sort::Columns(vec![]);
            return Ok(list);
        };
        if sort.is_empty() {
            return Err("InvalidArgumentException: Invalid sort parameter".into());
        }
        let re = regex::Regex::new(r#"(?i)^(.+) ([^"]+)$"#).unwrap();
        let mut new_sort = vec![];
        for col_dir in sort.split(',') {
            let (column, direction) = match re.captures(col_dir.trim()) {
                Some(m) => (m[1].to_string(), m[2].to_string()),
                None => (col_dir.to_string(), "ASC".to_string()),
            };
            set_sort(&mut new_sort, standardise_column(&column), direction);
        }
        self.sort_columns(new_sort)
    }

    /// sort($column, $direction)
    pub fn sort_by(&self, column: &str, direction: &str) -> Result<EagerLoadedList, String> {
        self.sort_columns(vec![(standardise_column(column), direction.to_string())])
    }

    /// sort([$column => $direction, …])
    pub fn sort_columns(&self, sort: Vec<(String, String)>) -> Result<EagerLoadedList, String> {
        if sort.is_empty() {
            return Err("InvalidArgumentException: Invalid sort parameter".into());
        }
        for (column, direction) in &sort {
            self.validate_sort_column(column)?;
            if !["asc", "desc"].contains(&direction.to_lowercase().as_str()) {
                return Err(format!("InvalidArgumentException: Invalid sort direction {direction}"));
            }
        }
        let mut list = self.clone();
        list.sort = Sort::Columns(sort);
        Ok(list)
    }

    /// shuffle()
    pub fn shuffle(&self) -> EagerLoadedList {
        let mut list = self.clone();
        list.sort = Sort::Shuffle;
        list
    }

    /// validateSortColumn(): a field of the class (sorting by relations is not supported)
    fn validate_sort_column(&self, column: &str) -> Result<(), String> {
        let mut column_name = column.to_string();
        if regex::Regex::new(r"(?i)^[A-Z0-9\._]+$").unwrap().is_match(column) {
            let mut relations: Vec<&str> = column.split('.').collect();
            let field_name = relations.pop().unwrap_or("");
            let mut model = self.data_class.clone();
            for relation in &relations {
                let prev = model.clone();
                model = DataObjectSchema::get_relation_class(&prev, relation).ok_or_else(|| format!("InvalidArgumentException: {relation} is not a relation on model {prev}"))?;
                let non_linear = DataObjectSchema::has_many_component(&prev, relation).is_some() || DataObjectSchema::many_many_component(&prev, relation).is_some();
                if non_linear {
                    return Err(format!("InvalidArgumentException: {relation} is not a linear relation on model {prev}"));
                }
            }
            if !column.contains('.') {
                if !DataObjectSchema::field_specs(&model).iter().any(|(f, _)| f == column) {
                    return Err(format!("SilverStripe\\ORM\\Connect\\DatabaseException: Unknown column \"{column}\""));
                }
                column_name = format!("\"{column}\"");
            } else {
                let prefix = DataList::apply_relation_prefix(&relations.iter().map(|r| r.to_string()).collect::<Vec<_>>());
                column_name = DataObjectSchema::sql_column_for_field(&model, field_name, &prefix).map_err(|e| format!("InvalidArgumentException: {e}"))?;
            }
            if !relations.is_empty() {
                return Err("InvalidArgumentException: Cannot sort by relations on EagerLoadedList".into());
            }
        }
        // If $columnName is equal to $col it means that it was originally raw sql or otherwise invalid.
        if column_name == column {
            return Err(format!("InvalidArgumentException: Invalid sort column {column}"));
        }
        Ok(())
    }

    /// reverse()
    pub fn reverse(&self) -> EagerLoadedList {
        let mut list = self.clone();
        if let Sort::Columns(cols) = &mut list.sort {
            for (_, dir) in cols.iter_mut() {
                *dir = if dir.to_uppercase() == "DESC" { "ASC".into() } else { "DESC".into() };
            }
        }
        list
    }

    /// limit($length, $offset)
    pub fn limit(&self, length: Option<usize>, offset: usize) -> Result<EagerLoadedList, String> {
        let mut list = self.clone();
        list.limit_offset = (length, offset);
        Ok(list)
    }

    /// limit() with signed arguments: negative values throw
    pub fn limit_signed(&self, length: Option<i64>, offset: i64) -> Result<EagerLoadedList, String> {
        if let Some(l) = length.filter(|l| *l < 0) {
            return Err(format!("InvalidArgumentException: $length can not be negative. {l} was provided."));
        }
        if offset < 0 {
            return Err(format!("InvalidArgumentException: $offset can not be negative. {offset} was provided."));
        }
        self.limit(length.map(|l| l as usize), offset as usize)
    }

    /// hasID($id)
    pub fn has_id(&self, id: i64) -> bool {
        self.get_finalised_rows().iter().any(|(i, _)| *i == id)
    }

    /// relation($relationName): the eager loaded lists of the records merged, if they are loaded
    pub fn relation(&self, relation_name: &str) -> Result<Option<EagerLoadedList>, String> {
        let ids: Vec<i64> = self.column("ID")?.iter().map(|v| v.to_int()).collect();
        let mut prototype: Option<EagerLoadedList> = None;
        let mut relations: Vec<Record> = vec![];
        for id in &ids {
            let Some(data) = self.eager_loaded_data.iter().find(|(i, _)| i == id).and_then(|(_, d)| d.iter().find(|(r, _)| r == relation_name)) else {
                continue;
            };
            let EagerLoaded::List(list) = &data.1 else { break };
            let list = list.borrow();
            relations.extend(list.get_rows());
            prototype = Some(list.clone());
        }
        if let (false, Some(p)) = (relations.is_empty(), prototype) {
            let mut relation = EagerLoadedList::new(&p.data_class, p.data_list_class, Some(ForeignId::Many(ids)), p.many_many_component.clone())?;
            relation.add_rows(relations)?;
            return Ok(Some(relation));
        }
        // Trigger a new DB query: `singleton($dataClass)->$relationName($ids)`, the list of a has_many /
        // many_many; a has_one / belongs_to gives a record, which isn't a Relation
        if DataObjectSchema::many_many_component_any(&self.data_class, relation_name)?.is_some()
            || DataObjectSchema::has_many_component(&self.data_class, relation_name).is_some()
        {
            return Ok(None);
        }
        if let Some(class) = DataObjectSchema::unary_component(&self.data_class, relation_name) {
            // an empty polymorphic has_one of the singleton: null
            if class == crate::orm::data_object_schema::DATA_OBJECT {
                return Ok(None);
            }
            return Err(format!(
                "TypeError: SilverStripe\\ORM\\EagerLoadedList::relation(): Return value must be of type ?SilverStripe\\ORM\\Relation, {class} returned"
            ));
        }
        Err(format!("BadMethodCallException: Object->__call(): the method '{relation_name}' does not exist on '{}'", self.data_class))
    }

    /// createDataObject($row): the record from the DataList, with its eager loaded data
    pub fn create_data_object(&self, row: Record) -> DataObject {
        let id = row_get(&row, "ID").map(|v| v.to_int()).unwrap_or(0);
        let mut record = DataList::create(&self.data_class).create_data_object(row);
        if let Some((_, data)) = self.eager_loaded_data.iter().find(|(i, _)| *i == id) {
            for (relation, d) in data {
                record.set_eager_loaded_data(relation, d.clone());
            }
        }
        record
    }

    /// getExtraData($componentName, $itemID)
    pub fn get_extra_data(&self, item_id: i64) -> Result<Vec<(String, PhpValue)>, String> {
        if self.data_list_class != MANY_MANY_LIST && self.data_list_class != MANY_MANY_THROUGH_LIST {
            return Err("BadMethodCallException: Cannot have extra fields on this list type".into());
        }
        let rows = self.get_finalised_rows();
        let Some((_, row)) = rows.iter().find(|(i, _)| *i == item_id) else { return Ok(vec![]) };
        if self.extra_fields.is_empty() {
            return Ok(vec![]);
        }
        Ok(self.extra_fields.iter().map(|(f, _)| (f.clone(), row_get(row, f).cloned().unwrap_or(PhpValue::Null))).collect())
    }

    /// getExtraFields()
    pub fn get_extra_fields(&self) -> Result<Vec<(String, String)>, String> {
        if self.data_list_class != MANY_MANY_LIST && self.data_list_class != MANY_MANY_THROUGH_LIST {
            return Err("BadMethodCallException: Cannot have extra fields on this list type".into());
        }
        Ok(self.extra_fields.clone())
    }

    /// getFinalisedRows(): sorted, then limited
    fn get_finalised_rows(&self) -> Vec<(i64, Record)> {
        self.do_limit(self.do_sort(self.rows.clone()))
    }

    fn do_limit(&self, rows: Vec<(i64, Record)>) -> Vec<(i64, Record)> {
        let (length, offset) = self.limit_offset;
        if length == Some(0) {
            return vec![];
        }
        rows.into_iter().skip(offset).take(length.unwrap_or(usize::MAX)).collect()
    }

    fn do_sort(&self, mut rows: Vec<(i64, Record)>) -> Vec<(i64, Record)> {
        match &self.sort {
            Sort::Columns(cols) if cols.is_empty() => rows,
            Sort::Shuffle => {
                // ArrayLib::shuffleAssociative()
                for i in (1..rows.len()).rev() {
                    let r = crate::php_hash::random_bytes(8);
                    let j = (u64::from_le_bytes(r.try_into().unwrap()) % (i as u64 + 1)) as usize;
                    rows.swap(i, j);
                }
                rows
            }
            Sort::Columns(cols) => {
                rows.sort_by(|(_, row), (_, other)| {
                    let mut compared = std::cmp::Ordering::Equal;
                    for (column, direction) in cols {
                        let a = row_get(row, column).cloned().unwrap_or(PhpValue::Null);
                        let b = row_get(other, column).cloned().unwrap_or(PhpValue::Null);
                        // numbers compare as numbers, everything else by strcasecmp()
                        compared = if is_numeric_not_string(&a) && is_numeric_not_string(&b) {
                            php_cmp(&a, &b)
                        } else {
                            strcasecmp(&a.to_php_string(), &b.to_php_string())
                        };
                        if compared != std::cmp::Ordering::Equal {
                            if direction.to_lowercase() == "desc" {
                                compared = compared.reverse();
                            }
                            break;
                        }
                    }
                    compared
                });
                rows
            }
        }
    }
}

/// sort() string parts: a later part of the same column replaces the direction in place
fn set_sort(sort: &mut Vec<(String, String)>, column: String, direction: String) {
    match sort.iter_mut().find(|(c, _)| *c == column) {
        Some(e) => e.1 = direction,
        None => sort.push((column, direction)),
    }
}

/// standardiseColumn(): `"Title"` → `Title`
fn standardise_column(column: &str) -> String {
    let column = column.trim();
    if regex::Regex::new(r#"^"[^"]+"$"#).unwrap().is_match(column) {
        return column.replace('"', "");
    }
    column.to_string()
}

fn is_numeric_not_string(v: &PhpValue) -> bool {
    matches!(v, PhpValue::Int(_) | PhpValue::Float(_))
}

/// strcasecmp(): ASCII case folding, byte order
fn strcasecmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.bytes().map(|c| c.to_ascii_lowercase()).cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
}

thread_local! {
    /// SearchFilter::$caseSensitiveByCollation
    static CASE_SENSITIVE_BY_COLLATION: RefCell<Option<bool>> = const { RefCell::new(None) };
}

/// SearchFilter::getCaseSensitiveByCollation(): `SELECT 'CASE' = 'case'` is 0 for a case sensitive collation
pub fn case_sensitive_by_collation(ds: &DataStore) -> Option<bool> {
    if let Some(v) = CASE_SENSITIVE_BY_COLLATION.with(|c| *c.borrow()) {
        return Some(v);
    }
    let rows = ds.prepared("SELECT 'CASE' = 'case'", &[]).ok()?;
    let v = rows.into_iter().next().and_then(|r| r.into_iter().next()).map(|(_, v)| v.to_int() == 0)?;
    CASE_SENSITIVE_BY_COLLATION.with(|c| *c.borrow_mut() = Some(v));
    Some(v)
}

/// the DataList of a relation list class (`$dataListClass::create()` / ManyManyList::create() /
/// ManyManyThroughList::create()) for the foreign IDs
pub fn relation_data_list(data_class: &str, list_class: &str, component: Option<&EagerManyManyComponent>, foreign_ids: Option<&[i64]>) -> Result<DataList, OrmError> {
    let ids_in = |ids: &[i64]| ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    match (list_class, component) {
        (MANY_MANY_THROUGH_LIST, Some(c)) => {
            let join_class = c.join_class.clone().unwrap_or_default();
            let manipulator = crate::orm::many_many_through_query_manipulator::ManyManyThroughQueryManipulator::new(&join_class, &c.child_field, &c.parent_field, data_class, &c.parent_class);
            let mut l = DataList::create(data_class).push_query_manipulator(Rc::new(manipulator));
            if let Some(ids) = foreign_ids {
                l = l.set_data_query_param("Foreign.ID", &ids_in(ids));
            }
            Ok(l)
        }
        (MANY_MANY_LIST, Some(c)) => {
            let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(data_class));
            let join = &c.join;
            let mut l = DataList::create(data_class).inner_join(join, &format!("\"{join}\".\"{}\" = \"{base}\".\"ID\"", c.child_field), None);
            // appendExtraFieldsToQuery()
            let extra: Vec<String> = c.extra_fields.iter().map(|(f, _)| f.clone()).collect();
            if !extra.is_empty() {
                l = l.add_select_from_table(join, &extra);
            }
            if let Some(ids) = foreign_ids {
                let key = format!("\"{join}\".\"{}\"", c.parent_field);
                l = if ids.len() == 1 { l.where_(&format!("{key} = ?"), vec![PhpValue::Int(ids[0])]) } else { l.where_(&format!("{key} IN ({})", ids_in(ids).replace(',', ", ")), vec![]) };
            }
            Ok(l)
        }
        (HAS_MANY_LIST, _) => {
            // `HasManyList::create($dataClass, '')`
            let mut l = crate::orm::has_many_list::HasManyList::new(data_class, "");
            if let Some(ids) = foreign_ids {
                l = l.for_foreign_id(ForeignId::from_ids(ids.to_vec()));
            }
            l.list()
        }
        _ => Ok(DataList::create(data_class)),
    }
}

// ---- DataList::eagerLoad(): fetchEagerLoadRelations() and its helpers ----

/// the eager loaded data of the top level records: `$eagerLoadedData[$relation][$id]`
pub type TopLevelEagerLoadedData = Vec<(String, Vec<(i64, EagerLoaded)>)>;

/// the parents of a level of a chain: the rows of the query, the records of a has_one / belongs_to or
/// the lists of a has_many / many_many
enum Parents {
    Query(Vec<Record>),
    Records(Vec<Rc<RefCell<DataObject>>>),
    Lists(Vec<Rc<RefCell<EagerLoadedList>>>),
}

/// an entry of getEagerLoadParentMap(): `true` (a top level record), a record or a list
#[derive(Clone)]
enum ParentRef {
    Top,
    Record(Rc<RefCell<DataObject>>),
    List(Rc<RefCell<EagerLoadedList>>),
}

/// getEagerLoadVariables(): the relation's component
enum Component {
    HasOne { join_field: String, join_class: Option<String> },
    BelongsTo { join_field: String, polymorphic: bool, parent_class: String },
    HasMany(String),
    ManyMany(EagerManyManyComponent),
}

impl Component {
    fn kind(&self) -> &'static str {
        match self {
            Component::HasOne { .. } => "has_one",
            Component::BelongsTo { .. } => "belongs_to",
            Component::HasMany(_) => "has_many",
            Component::ManyMany(_) => "many_many",
        }
    }
}

fn err(message: String) -> OrmError {
    match message.strip_prefix("InvalidArgumentException: ") {
        Some(m) => OrmError::invalid_argument(m),
        None => OrmError::from(message),
    }
}

/// getEagerLoadVariables($relationChain, $relationName, $parentDataClass): (class, component)
fn get_eager_load_variables(relation_chain: &str, relation_name: &str, parent: &str) -> Result<(String, Component), OrmError> {
    use crate::orm::data_object_schema::DATA_OBJECT;
    if let Some(c) = DataObjectSchema::has_one_component(parent, relation_name) {
        let join_class = (c == DATA_OBJECT).then(|| format!("{relation_name}Class"));
        return Ok((c, Component::HasOne { join_field: format!("{relation_name}ID"), join_class }));
    }
    if let Some(c) = DataObjectSchema::belongs_to_component(parent, relation_name, true) {
        let (_, join_field, polymorphic) = DataObjectSchema::belongs_to_and_has_many_details(parent, relation_name, "belongs_to").map_err(|e| err(format!("InvalidArgumentException: {e}")))?;
        return Ok((c, Component::BelongsTo { join_field, polymorphic, parent_class: parent.to_string() }));
    }
    if let Some((c, _)) = DataObjectSchema::has_many_component(parent, relation_name) {
        let (_, join_field, _) = DataObjectSchema::belongs_to_and_has_many_details(parent, relation_name, "has_many").map_err(|e| err(format!("InvalidArgumentException: {e}")))?;
        return Ok((c, Component::HasMany(join_field)));
    }
    if let Some(c) = DataObjectSchema::many_many_component_any(parent, relation_name).map_err(err)? {
        let extra = DataObjectSchema::many_many_extra_fields_for_component(parent, relation_name).unwrap_or_default();
        let component = EagerManyManyComponent::from_component(&c, extra);
        return Ok((component.child_class.clone(), Component::ManyMany(component)));
    }
    Err(err(format!("InvalidArgumentException: Invalid relation passed to eagerLoad() - {relation_chain}")))
}

struct EagerLoader<'a> {
    ds: &'a DataStore,
    list: &'a DataList,
    eager_loaded_data: TopLevelEagerLoadedData,
}

/// fetchEagerLoadRelations(): load the eagerLoad() chains of the list for its rows; returns the data of
/// the top level records (setDataObjectEagerLoadedData())
pub fn fetch_eager_load_relations(ds: &DataStore, list: &DataList, rows: &[Record]) -> Result<TopLevelEagerLoadedData, OrmError> {
    if list.eager_load_relation_chains().is_empty() || rows.is_empty() {
        return Ok(vec![]);
    }
    let top_level_ids: Vec<i64> = rows.iter().map(|r| row_get(r, "ID").map(|v| v.to_int()).unwrap_or(0)).collect();
    let mut loader = EagerLoader { ds, list, eager_loaded_data: vec![] };
    for relation_chain in list.eager_load_relation_chains() {
        let mut parent_data_class = list.data_class().to_string();
        let mut parent_ids = top_level_ids.clone();
        let mut parents = Parents::Query(rows.to_vec());
        let mut chain_to_date: Vec<&str> = vec![];
        let mut polymorphic_encountered = false;
        for relation_name in relation_chain.split('.') {
            if parent_ids.is_empty() {
                break;
            }
            if polymorphic_encountered {
                let polymorphic_relation = chain_to_date.last().copied().unwrap_or("");
                return Err(err(format!(
                    "InvalidArgumentException: Invalid relation passed to eagerLoad() - {relation_chain}. Further nested relations are not supported after polymorphic has_one relation {polymorphic_relation}."
                )));
            }
            chain_to_date.push(relation_name);
            let chain = chain_to_date.join(".");
            let (relation_data_class, component) = get_eager_load_variables(relation_chain, relation_name, &parent_data_class)?;
            let (next, ids) = match &component {
                Component::HasOne { join_field, join_class } => {
                    if join_class.is_some() {
                        polymorphic_encountered = true;
                    }
                    loader.fetch_has_one(&parents, join_field, join_class.as_deref(), &relation_data_class, &chain, relation_name)?
                }
                Component::BelongsTo { .. } => loader.fetch_belongs_to(&parents, &parent_ids, &component, &relation_data_class, &chain, relation_name)?,
                Component::HasMany(field) => loader.fetch_has_many(&parents, &parent_ids, field, &relation_data_class, &chain, relation_name)?,
                Component::ManyMany(c) => loader.fetch_many_many(&parents, c, &parent_ids, &relation_data_class, &chain, relation_name)?,
            };
            parents = next;
            parent_ids = ids;
            parent_data_class = relation_data_class;
        }
    }
    Ok(loader.eager_loaded_data)
}

impl EagerLoader<'_> {
    /// `$this->eagerLoadedData[$relationChain][$parentID][$relationName] = $data` (a top level
    /// record: the chain is the relation)
    fn set_top(&mut self, relation_chain: &str, parent_id: i64, data: EagerLoaded) {
        let pos = match self.eager_loaded_data.iter().position(|(c, _)| c == relation_chain) {
            Some(p) => p,
            None => {
                self.eager_loaded_data.push((relation_chain.to_string(), vec![]));
                self.eager_loaded_data.len() - 1
            }
        };
        let by_id = &mut self.eager_loaded_data[pos].1;
        match by_id.iter_mut().find(|(i, _)| *i == parent_id) {
            Some(e) => e.1 = data,
            None => by_id.push((parent_id, data)),
        }
    }

    fn has_callback(&self, chain: &str) -> bool {
        self.list.eager_load_callback(chain).is_some()
    }

    /// fetchEagerLoadHasOne()
    fn fetch_has_one(&mut self, parents: &Parents, id_field: &str, class_field: Option<&str>, relation_data_class: &str, relation_chain: &str, relation_name: &str) -> Result<(Parents, Vec<i64>), OrmError> {
        if self.has_callback(relation_chain) {
            return Err(OrmError::logic(format!("Cannot manipulate eagerloading query for has_one relation {relation_name}")));
        }
        enum AddTo {
            Top(i64),
            Record(Rc<RefCell<DataObject>>),
            ListEntry(i64, Rc<RefCell<EagerLoadedList>>),
        }
        // $fetchedIDs[$class][$id] and $addTo[$class][$id][]
        let mut fetched_ids: Vec<(String, Vec<i64>)> = vec![];
        let mut add_to: Vec<(String, i64, Vec<AddTo>)> = vec![];
        let mut note = |class: String, id: i64, a: AddTo| {
            match fetched_ids.iter_mut().find(|(c, _)| *c == class) {
                Some((_, ids)) if ids.contains(&id) => {}
                Some((_, ids)) => ids.push(id),
                None => fetched_ids.push((class.clone(), vec![id])),
            }
            match add_to.iter_mut().find(|(c, i, _)| *c == class && *i == id) {
                Some(e) => e.2.push(a),
                None => add_to.push((class, id, vec![a])),
            }
        };
        let class_of = |row_class: Option<PhpValue>| match class_field {
            Some(_) => row_class.map(|v| v.to_php_string()).unwrap_or_default(),
            None => relation_data_class.to_string(),
        };
        match parents {
            Parents::Query(rows) => {
                for row in rows {
                    let id = row_get(row, id_field).map(|v| v.to_int()).unwrap_or(0);
                    if id != 0 {
                        let class = class_of(class_field.and_then(|f| row_get(row, f).cloned()));
                        note(class, id, AddTo::Top(row_get(row, "ID").map(|v| v.to_int()).unwrap_or(0)));
                    }
                }
            }
            Parents::Records(records) => {
                for r in records {
                    let o = r.borrow();
                    let id = o.get_field(id_field).to_int();
                    if id != 0 {
                        let class = class_of(class_field.map(|f| o.get_field(f)));
                        note(class, id, AddTo::Record(r.clone()));
                    }
                }
            }
            Parents::Lists(lists) => {
                for l in lists {
                    for row in l.borrow().get_rows() {
                        let id = row_get(&row, id_field).map(|v| v.to_int()).unwrap_or(0);
                        if id != 0 {
                            let class = class_of(class_field.and_then(|f| row_get(&row, f).cloned()));
                            note(class, id, AddTo::ListEntry(row_get(&row, "ID").map(|v| v.to_int()).unwrap_or(0), l.clone()));
                        }
                    }
                }
            }
        }
        let mut fetched_records: Vec<Rc<RefCell<DataObject>>> = vec![];
        for (class, ids) in &fetched_ids {
            for fetched in DataList::create(class).by_ids(ids).to_vec(self.ds)? {
                let fetched_id = fetched.id();
                let fetched = Rc::new(RefCell::new(fetched));
                fetched_records.push(fetched.clone());
                let Some((_, _, targets)) = add_to.iter().find(|(c, i, _)| c == class && *i == fetched_id) else {
                    return Err(OrmError::logic(format!("Couldn't find parent for record {class} on has_one relation {relation_name}")));
                };
                for target in targets {
                    let data = EagerLoaded::Record(fetched.clone());
                    match target {
                        AddTo::Record(o) => o.borrow_mut().set_eager_loaded_data(relation_name, data),
                        AddTo::ListEntry(id, l) => l.borrow_mut().add_eager_loaded_data(relation_name, *id, data),
                        AddTo::Top(id) => self.set_top(relation_chain, *id, data),
                    }
                }
            }
        }
        let ids = match class_field {
            None => fetched_ids.into_iter().find(|(c, _)| c == relation_data_class).map(|(_, ids)| ids).unwrap_or_default(),
            // the IDs by class: only whether there are any matters (nesting stops at a polymorphic has_one)
            Some(_) => fetched_ids.into_iter().flat_map(|(_, ids)| ids).collect(),
        };
        Ok((Parents::Records(fetched_records), ids))
    }

    /// fetchEagerLoadBelongsTo()
    fn fetch_belongs_to(&mut self, parents: &Parents, parent_ids: &[i64], component: &Component, relation_data_class: &str, relation_chain: &str, relation_name: &str) -> Result<(Parents, Vec<i64>), OrmError> {
        if self.has_callback(relation_chain) {
            return Err(OrmError::logic(format!("Cannot manipulate eagerloading query for belongs_to relation {relation_name}")));
        }
        let Component::BelongsTo { join_field, .. } = component else { unreachable!() };
        let ids = PhpValue::list(parent_ids.iter().map(|i| PhpValue::Int(*i)).collect());
        let fetched_records = DataList::create(relation_data_class).filter_by(&[(join_field.as_str(), ids)]).map_err(err)?.to_vec(self.ds)?;
        let parent_map = get_eager_load_parent_map(parents, parent_ids, relation_name, "belongs_to")?;
        let mut fetched_ids = vec![];
        let mut found_parent_ids = vec![];
        let mut records = vec![];
        for fetched in fetched_records {
            fetched_ids.push(fetched.id());
            let parent_id = fetched.get_field(join_field).to_int();
            found_parent_ids.push(parent_id);
            let fetched = Rc::new(RefCell::new(fetched));
            records.push(fetched.clone());
            self.add_eager_loaded_data_to_parent(&parent_map, parent_id, relation_chain, relation_name, EagerLoaded::Record(fetched), "belongs_to")?;
        }
        let missing: Vec<i64> = parent_ids.iter().filter(|i| !found_parent_ids.contains(i)).copied().collect();
        self.fill_empty_eager_loaded_relations(&parent_map, &missing, relation_chain, relation_name, component, relation_data_class, None)?;
        Ok((Parents::Records(records), fetched_ids))
    }

    /// fetchEagerLoadHasMany()
    fn fetch_has_many(&mut self, parents: &Parents, parent_ids: &[i64], has_many_id_field: &str, relation_data_class: &str, relation_chain: &str, relation_name: &str) -> Result<(Parents, Vec<i64>), OrmError> {
        let ids = PhpValue::list(parent_ids.iter().map(|i| PhpValue::Int(*i)).collect());
        let fetch_list = DataList::create(relation_data_class).filter_by(&[(has_many_id_field, ids)]).map_err(err)?;
        let fetch_list = self.manipulate_eager_loading_query(fetch_list, relation_chain, "has_many")?;
        let fetched_rows = fetch_list.rows(self.ds)?;
        let mut fetched_ids = vec![];
        let mut lists: Vec<(i64, Rc<RefCell<EagerLoadedList>>)> = vec![];
        let parent_map = get_eager_load_parent_map(parents, parent_ids, relation_name, "has_many")?;
        for row in fetched_rows {
            fetched_ids.push(row_get(&row, "ID").map(|v| v.to_int()).unwrap_or(0));
            let parent_id = row_get(&row, has_many_id_field).map(|v| v.to_int()).unwrap_or(0);
            let list = match lists.iter().find(|(p, _)| *p == parent_id) {
                Some((_, l)) => l.clone(),
                None => {
                    let l = Rc::new(RefCell::new(EagerLoadedList::new(relation_data_class, HAS_MANY_LIST, Some(ForeignId::One(parent_id)), None).map_err(err)?));
                    lists.push((parent_id, l.clone()));
                    self.add_eager_loaded_data_to_parent(&parent_map, parent_id, relation_chain, relation_name, EagerLoaded::List(l.clone()), "has_many")?;
                    l
                }
            };
            list.borrow_mut().add_row(row).map_err(err)?;
        }
        let missing: Vec<i64> = parent_ids.iter().filter(|i| !lists.iter().any(|(p, _)| p == *i)).copied().collect();
        self.fill_empty_eager_loaded_relations(&parent_map, &missing, relation_chain, relation_name, &Component::HasMany(has_many_id_field.into()), relation_data_class, Some(HAS_MANY_LIST))?;
        Ok((Parents::Lists(lists.into_iter().map(|(_, l)| l).collect()), fetched_ids))
    }

    /// fetchEagerLoadManyMany()
    fn fetch_many_many(&mut self, parents: &Parents, component: &EagerManyManyComponent, parent_ids: &[i64], relation_data_class: &str, relation_chain: &str, relation_name: &str) -> Result<(Parents, Vec<i64>), OrmError> {
        let (parent_id_field, child_id_field, join_table) = (&component.parent_field, &component.child_field, &component.join);
        let relation_list_class = if component.join_class.is_some() { MANY_MANY_THROUGH_LIST } else { MANY_MANY_LIST };
        let fetch_list = relation_data_list(relation_data_class, relation_list_class, Some(component), Some(parent_ids))?;
        let fetch_list = self.manipulate_eager_loading_query(fetch_list, relation_chain, "many_many")?;
        let mut fetched_rows_array: Vec<(i64, Record)> = vec![];
        let mut fetched_ids: Vec<i64> = vec![];
        for row in fetch_list.rows(self.ds)? {
            let id = row_get(&row, "ID").map(|v| v.to_int()).unwrap_or(0);
            match fetched_rows_array.iter_mut().find(|(i, _)| *i == id) {
                Some(e) => e.1 = row,
                None => fetched_rows_array.push((id, row)),
            }
            fetched_ids.push(id);
        }
        let mut join_rows: Vec<Record> = vec![];
        if !parent_ids.is_empty() && !fetched_ids.is_empty() {
            let implode = |ids: &[i64]| ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
            // MySQLDatabase::sortByField()
            let order_by = format!("FIELD({child_id_field}, {})", implode(&fetched_ids));
            let join_query = format!(
                "SELECT * FROM \"{join_table}\" WHERE \"{parent_id_field}\" IN ({}) AND \"{child_id_field}\" IN ({}) ORDER BY {order_by}",
                implode(parent_ids),
                implode(&fetched_ids)
            );
            join_rows = self.ds.query(&join_query)?.0;
        }
        let parent_map = get_eager_load_parent_map(parents, parent_ids, relation_name, "many_many")?;
        let mut lists: Vec<(i64, Rc<RefCell<EagerLoadedList>>)> = vec![];
        for row in join_rows {
            let parent_id = row_get(&row, parent_id_field).map(|v| v.to_int()).unwrap_or(0);
            let child_id = row_get(&row, child_id_field).map(|v| v.to_int()).unwrap_or(0);
            let Some((_, relation_item)) = fetched_rows_array.iter().find(|(i, _)| *i == child_id) else {
                return Err(err("TypeError: EagerLoadedList::addRow(): Argument #1 ($row) must be of type array, null given".into()));
            };
            let list = match lists.iter().find(|(p, _)| *p == parent_id) {
                Some((_, l)) => l.clone(),
                None => {
                    let l = Rc::new(RefCell::new(EagerLoadedList::new(relation_data_class, relation_list_class, Some(ForeignId::One(parent_id)), Some(component.clone())).map_err(err)?));
                    lists.push((parent_id, l.clone()));
                    self.add_eager_loaded_data_to_parent(&parent_map, parent_id, relation_chain, relation_name, EagerLoaded::List(l.clone()), "many_many")?;
                    l
                }
            };
            list.borrow_mut().add_row(relation_item.clone()).map_err(err)?;
        }
        let missing: Vec<i64> = parent_ids.iter().filter(|i| !lists.iter().any(|(p, _)| p == *i)).copied().collect();
        self.fill_empty_eager_loaded_relations(&parent_map, &missing, relation_chain, relation_name, &Component::ManyMany(component.clone()), relation_data_class, Some(relation_list_class))?;
        Ok((Parents::Lists(lists.into_iter().map(|(_, l)| l).collect()), fetched_ids))
    }

    /// addEagerLoadedDataToParent()
    fn add_eager_loaded_data_to_parent(&mut self, parent_map: &[(i64, Vec<ParentRef>)], parent_id: i64, relation_chain: &str, relation_name: &str, data: EagerLoaded, relation_type: &str) -> Result<(), OrmError> {
        let Some((_, refs)) = parent_map.iter().find(|(i, r)| *i == parent_id && !r.is_empty()) else {
            return Err(OrmError::logic(format!("Couldn't find parent for {relation_type} relation {relation_name}")));
        };
        for parent in refs {
            match parent {
                ParentRef::Top => self.set_top(relation_chain, parent_id, data.clone()),
                ParentRef::Record(o) => o.borrow_mut().set_eager_loaded_data(relation_name, data.clone()),
                ParentRef::List(l) => l.borrow_mut().add_eager_loaded_data(relation_name, parent_id, data.clone()),
            }
        }
        Ok(())
    }

    /// manipulateEagerLoadingQuery(): the chain's callback; no limit allowed
    fn manipulate_eager_loading_query(&self, mut fetch_list: DataList, relation_chain: &str, relation_type: &str) -> Result<DataList, OrmError> {
        if let Some(cb) = self.list.eager_load_callback(relation_chain) {
            fetch_list = (cb.0)(fetch_list);
        }
        let (limit, offset) = fetch_list.get_limit();
        if limit.is_some() || offset != 0 {
            return Err(OrmError::logic(format!("Cannot apply limit to eagerloaded data for {relation_type} relation {relation_chain}.")));
        }
        Ok(fetch_list)
    }

    /// fillEmptyEagerLoadedRelations(): an empty record or list for the parents without related data
    fn fill_empty_eager_loaded_relations(&mut self, parent_map: &[(i64, Vec<ParentRef>)], missing_parent_ids: &[i64], relation_chain: &str, relation_name: &str, component: &Component, relation_data_class: &str, relation_list_class: Option<&'static str>) -> Result<(), OrmError> {
        for id in missing_parent_ids {
            let dummy = match component {
                Component::HasOne { .. } => EagerLoaded::record(DataObject::create(self.ds, relation_data_class)),
                Component::BelongsTo { join_field, polymorphic, parent_class } => {
                    let mut o = DataObject::create(self.ds, relation_data_class);
                    if *polymorphic {
                        o.set_field(&format!("{join_field}ID"), PhpValue::Int(*id));
                        o.set_field(&format!("{join_field}Class"), PhpValue::Str(parent_class.clone()));
                    } else {
                        o.set_field(join_field, PhpValue::Int(*id));
                    }
                    EagerLoaded::record(o)
                }
                Component::HasMany(_) => EagerLoaded::list(EagerLoadedList::new(relation_data_class, relation_list_class.unwrap_or(HAS_MANY_LIST), Some(ForeignId::One(*id)), None).map_err(err)?),
                Component::ManyMany(c) => EagerLoaded::list(EagerLoadedList::new(relation_data_class, relation_list_class.unwrap_or(MANY_MANY_LIST), Some(ForeignId::One(*id)), Some(c.clone())).map_err(err)?),
            };
            self.add_eager_loaded_data_to_parent(parent_map, *id, relation_chain, relation_name, dummy, component.kind())?;
        }
        Ok(())
    }
}

/// getEagerLoadParentMap(): the parents of each parent ID
fn get_eager_load_parent_map(parents: &Parents, parent_ids: &[i64], _relation_name: &str, _relation_type: &str) -> Result<Vec<(i64, Vec<ParentRef>)>, OrmError> {
    let mut map: Vec<(i64, Vec<ParentRef>)> = vec![];
    match parents {
        Parents::Query(_) => {
            for id in parent_ids {
                if !map.iter().any(|(i, _)| i == id) {
                    map.push((*id, vec![ParentRef::Top]));
                }
            }
        }
        Parents::Records(records) => {
            for r in records {
                let id = r.borrow().id();
                if !map.iter().any(|(i, _)| *i == id) {
                    map.push((id, vec![ParentRef::Record(r.clone())]));
                }
            }
        }
        Parents::Lists(lists) => {
            for l in lists {
                let ids: Vec<i64> = l.borrow().column("ID").map_err(err)?.iter().map(|v| v.to_int()).collect();
                for id in ids {
                    match map.iter_mut().find(|(i, _)| *i == id) {
                        Some(e) => e.1.push(ParentRef::List(l.clone())),
                        None => map.push((id, vec![ParentRef::List(l.clone())])),
                    }
                }
            }
        }
    }
    Ok(map)
}
