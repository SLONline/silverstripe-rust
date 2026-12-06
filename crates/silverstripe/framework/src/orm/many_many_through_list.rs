//! `SilverStripe\ORM\ManyManyThroughList` – a many_many relation through a join DataObject (`through`):
//! the list of the related class with a ManyManyThroughQueryManipulator, which inner joins the join records
//! of the owner(s) in `Foreign.ID` (selected as `{JoinTable}_{Column}`). add(), removeByID() and removeAll()
//! write and delete the join records as DataObjects through the parent relationship (a HasManyList, or a
//! PolymorphicHasManyList when the `from` has_one is polymorphic).

use std::rc::Rc;

use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError, Record};
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::orm::has_many_list::HasManyList;
use crate::orm::many_many_through_query_manipulator::ManyManyThroughQueryManipulator;
use crate::orm::polymorphic_has_many_list::PolymorphicHasManyList;
use crate::orm::relation_list::{CallbackList, ForeignId};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// the record key marking an object queried in `Versioned.mode = latest_versions` (its query params
/// are inherited by its relation lists)
pub const LATEST_VERSIONS_MODE: &str = "__Versioned.mode.latest_versions";

/// whether `owner` was queried with `Versioned.mode = latest_versions`
pub fn is_latest_versions(owner: &DataObject) -> bool {
    owner.record().iter().any(|(k, _)| k == LATEST_VERSIONS_MODE)
}

/// The item of add(): a record of the data class or an ID
pub enum ThroughItem<'a> {
    /// the ID of a related record
    Id(i64),
    /// a related record
    Record(&'a mut DataObject),
}

/// `ManyManyThroughList`: the related records of a many_many relation through a join class.
#[derive(Clone)]
pub struct ManyManyThroughList {
    /// the related class (`to`)
    pub data_class: String,
    /// protected $manipulator
    manipulator: Rc<ManyManyThroughQueryManipulator>,
    /// the `Foreign.ID` query param (forForeignID())
    foreign_id: Option<ForeignId>,
    /// the query params the list inherits from its owner (Versioned.mode …)
    query_params: Vec<(String, String)>,
    add_callbacks: Option<CallbackList<DataObject>>,
    remove_callbacks: Option<CallbackList<[i64]>>,
    /// orderBy() of the list (the join class's default_sort, getManyManyComponents())
    order_by: Option<String>,
}

impl ManyManyThroughList {
    /// __construct($dataClass, $joinClass, $localKey, $foreignKey, $extraFields = [], $foreignClass = null,
    /// $parentClass = null): the manipulator is pushed onto the data query
    pub fn new(data_class: &str, join_class: &str, local_key: &str, foreign_key: &str, foreign_class: Option<&str>, parent_class: Option<&str>) -> ManyManyThroughList {
        ManyManyThroughList {
            data_class: data_class.into(),
            manipulator: Rc::new(ManyManyThroughQueryManipulator::new(join_class, local_key, foreign_key, foreign_class.unwrap_or(""), parent_class.unwrap_or(""))),
            foreign_id: None,
            query_params: vec![],
            add_callbacks: None,
            remove_callbacks: None,
            order_by: None,
        }
    }

    /// DataObject::getManyManyComponents() of a `through` relation whose `from` has_one is polymorphic
    /// (SiteTreeLink, FileLink): `$from` / `$to` are the join class's has_one names, the owner's ID is the
    /// foreign ID and its query params (latest_versions) are inherited
    pub fn for_owner(owner: &DataObject, data_class: &str, join_class: &str, from: &str, to: &str) -> ManyManyThroughList {
        let mut list = ManyManyThroughList::new(data_class, join_class, &format!("{to}ID"), from, Some(DATA_OBJECT), Some(owner.class())).for_foreign_id(ForeignId::One(owner.id()));
        if is_latest_versions(owner) {
            list.query_params.push(("Versioned.mode".into(), "latest_versions".into()));
        }
        list
    }

    /// RelationList::forForeignID($id)
    pub fn for_foreign_id(mut self, id: ForeignId) -> ManyManyThroughList {
        self.foreign_id = Some(id);
        self
    }

    /// RelationList::getForeignID()
    pub fn get_foreign_id(&self) -> Option<&ForeignId> {
        self.foreign_id.as_ref()
    }

    /// the manipulator of the list
    pub fn manipulator(&self) -> &ManyManyThroughQueryManipulator {
        &self.manipulator
    }

    /// RelationList::addCallbacks()
    pub fn add_callbacks(&mut self) -> &mut CallbackList<DataObject> {
        self.add_callbacks.get_or_insert_with(CallbackList::default)
    }

    /// RelationList::removeCallbacks()
    pub fn remove_callbacks(&mut self) -> &mut CallbackList<[i64]> {
        self.remove_callbacks.get_or_insert_with(CallbackList::default)
    }

    /// the DataList of the relation: the related class with the manipulator and `Foreign.ID`
    pub fn data_list(&self) -> DataList {
        let mut list = DataList::create(&self.data_class).push_query_manipulator(self.manipulator.clone());
        if let Some(id) = &self.foreign_id {
            let ids = match id {
                ForeignId::One(i) => i.to_string(),
                ForeignId::Many(v) => v.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","),
            };
            list = list.set_data_query_param("Foreign.ID", &ids);
        }
        for (k, v) in &self.query_params {
            list = list.set_data_query_param(k, v);
        }
        if let Some(o) = &self.order_by {
            list = list.order_by(o);
        }
        list
    }

    /// DataList::orderBy($orderBy) of the list
    pub fn order_by(mut self, order_by: &str) -> ManyManyThroughList {
        self.order_by = Some(order_by.to_string());
        self
    }

    /// foreignIDFilter(): none, the manipulator applies the foreign ID to the join records
    pub fn foreign_id_filter(&self) -> Vec<(String, PhpValue)> {
        vec![]
    }

    /// createDataObject($row): the record without the `{JoinAlias}_` columns, and the join record made of
    /// them (hydrated when it has an ID) – `$record->setJoin($joinRecord, $joinAlias)`
    pub fn create_data_object(&self, list: &DataList, row: Record) -> (DataObject, Option<DataObject>) {
        let prefix = format!("{}_", self.manipulator.get_join_alias());
        let (join_row, row): (Record, Record) = row.into_iter().partition(|(k, _)| k.starts_with(&prefix));
        let join_row: Record = join_row.into_iter().map(|(k, v)| (k[prefix.len()..].to_string(), v)).collect();
        // Create parent record
        let record = list.create_data_object(row);
        // Create joined record
        if join_row.is_empty() {
            return (record, None);
        }
        // CREATE_HYDRATED with an ID, else CREATE_OBJECT (a record not in the database)
        let join_class = self.manipulator.join_class.clone();
        let mut join_record = DataObject::hydrated(&join_class, join_row);
        if !join_record.get_field("ID").truthy() {
            join_record = DataObject::hydrated(&join_class, join_record.record().iter().filter(|(k, _)| k != "ID").cloned().collect());
        }
        join_record.set_source_query_params(Some(self.extract_inheritable_query_parameters(list)));
        (record, Some(join_record))
    }

    /// ManyManyThroughQueryManipulator::extractInheritableQueryParameters($query): the list's query
    /// params without the `Foreign.` ones, through `getInheritableQueryParams()` of a new record of the
    /// data class (Versioned::updateInheritableQueryParams(): `all_versions` and `version` fall back to
    /// the draft stage; the new record has no ID, so getLastEditedAndStageForVersion() finds no version)
    pub fn extract_inheritable_query_parameters(&self, list: &DataList) -> Vec<(String, String)> {
        let mut params: Vec<(String, String)> = list
            .get_query_params_in(crate::orm::Stage::Draft)
            .unwrap_or_default()
            .into_iter()
            .filter(|(k, _)| !k.to_ascii_lowercase().starts_with("foreign."))
            .collect();
        let versioned = DataObjectSchema::has_extension(&self.data_class, "SilverStripe\\Versioned\\Versioned");
        let mode = params.iter().find(|(k, _)| k == "Versioned.mode").map(|(_, v)| v.clone());
        if versioned && matches!(mode.as_deref(), Some("all_versions") | Some("version")) {
            params.retain(|(k, _)| k != "Versioned.version");
            let mut set = |k: &str, v: &str| match params.iter_mut().find(|(n, _)| n == k) {
                Some(e) => e.1 = v.to_string(),
                None => params.push((k.to_string(), v.to_string())),
            };
            set("Versioned.mode", "stage");
            set("Versioned.stage", "Stage");
        }
        params
    }

    /// the related records read in `stage`, each with its join record (`$item->getJoin()`)
    pub fn items_with_join(&self, ds: &DataStore, stage: crate::orm::Stage) -> Result<Vec<(DataObject, DataObject)>, OrmError> {
        if DataObjectSchema::spec(&self.data_class).is_none() {
            return Ok(vec![]);
        }
        let list = self.data_list().in_stage(stage);
        let rows = list.rows(ds)?;
        Ok(rows.into_iter().filter_map(|row| match self.create_data_object(&list, row) {
            (item, Some(join)) => Some((item, join)),
            _ => None,
        }).collect())
    }

    /// `$list->limit(null)->sort(null)->column('ID')`: the IDs of the related records
    pub fn column_ids(&self, ds: &DataStore) -> Result<Vec<i64>, OrmError> {
        if DataObjectSchema::spec(&self.data_class).is_none() {
            return Ok(vec![]);
        }
        Ok(self.data_list().limit_offset(None, 0).without_sort().column(ds, "ID")?.iter().map(|v| v.to_int()).collect())
    }

    /// the join records of the owner(s) (`getParentRelationship()`) for the related ID
    fn join_records(&self, ds: &DataStore, item_id: i64) -> Result<Vec<DataObject>, OrmError> {
        let has_many_list = self.manipulator.get_parent_relationship(self.data_list().data_query())?;
        has_many_list.filter(&self.manipulator.local_key, PhpValue::Int(item_id)).without_sort().to_vec(ds)
    }

    /// remove($item)
    pub fn remove(&self, ds: &DataStore, item: &DataObject) -> Result<(), OrmError> {
        if !DataObjectSchema::ancestry(item.class()).iter().any(|c| *c == self.data_class) {
            return Err(OrmError::invalid_argument(format!("ManyManyThroughList::remove() expecting a {} object", self.data_class)));
        }
        self.remove_by_id(ds, item.id())
    }

    /// removeByID($itemID): delete the join records with a local key of the ID (as many_many deletions do)
    pub fn remove_by_id(&self, ds: &DataStore, item_id: i64) -> Result<(), OrmError> {
        // Find has_many row with a local key matching the given id
        for mut record in self.join_records(ds, item_id)? {
            record.delete(ds)?;
        }
        if let Some(cb) = &self.remove_callbacks {
            if item_id != 0 {
                cb.call(&[item_id]);
            }
        }
        Ok(())
    }

    /// removeAll(): delete the join records of the related records in the list (filtered by the foreign
    /// ID key and the local key only)
    pub fn remove_all(&self, ds: &DataStore) -> Result<(), OrmError> {
        // Get the IDs of records in the current list
        let affected_ids = self.column_ids(ds)?;
        if affected_ids.is_empty() {
            return Ok(());
        }
        let foreign_id = match &self.foreign_id {
            Some(ForeignId::One(i)) => PhpValue::Int(*i),
            Some(ForeignId::Many(v)) => PhpValue::list(v.iter().map(|i| PhpValue::Int(*i)).collect()),
            None => PhpValue::Null,
        };
        // Get the join records that apply for the current list
        let records = DataList::create(&self.manipulator.join_class)
            .filter_by(&[
                (self.manipulator.get_foreign_id_key().as_str(), foreign_id),
                (self.manipulator.local_key.as_str(), PhpValue::list(affected_ids.iter().map(|i| PhpValue::Int(*i)).collect())),
            ])
            .map_err(OrmError::invalid_argument)?;
        // Disabling sort improves performance
        for mut record in records.without_sort().to_vec(ds)? {
            record.delete(ds)?;
        }
        if let Some(cb) = &self.remove_callbacks {
            cb.call(&affected_ids);
        }
        Ok(())
    }

    /// add($itemID)
    pub fn add(&self, ds: &DataStore, item_id: i64) -> Result<(), OrmError> {
        self.add_item(ds, ThroughItem::Id(item_id), &[])
    }

    /// add($itemID, $extraFields)
    pub fn add_with_extra_fields(&self, ds: &DataStore, item_id: i64, extra_fields: &[(String, PhpValue)]) -> Result<(), OrmError> {
        self.add_item(ds, ThroughItem::Id(item_id), extra_fields)
    }

    /// add($item, $extraFields): existing join records of the item get the extra fields written; a join
    /// record (with the extra fields) is added for each foreign ID without one
    pub fn add_item(&self, ds: &DataStore, item: ThroughItem<'_>, extra_fields: &[(String, PhpValue)]) -> Result<(), OrmError> {
        // Determine ID of new record
        let (item_id, mut record_item) = match item {
            ThroughItem::Id(id) => (id, None),
            ThroughItem::Record(r) if DataObjectSchema::ancestry(r.class()).iter().any(|c| *c == self.data_class) => {
                if !r.is_in_db() {
                    r.write(ds)?;
                }
                (r.id(), Some(r))
            }
            ThroughItem::Record(_) => {
                return Err(OrmError::invalid_argument(format!("ManyManyThroughList::add() expecting a {} object, or ID value", self.data_class)));
            }
        };
        if item_id == 0 {
            return Err(OrmError::invalid_argument("ManyManyThroughList::add() could not add record without ID"));
        }
        // Validate foreignID
        let foreign_ids: Vec<i64> = match &self.foreign_id {
            Some(ForeignId::One(i)) if *i != 0 => vec![*i],
            Some(ForeignId::Many(v)) if !v.is_empty() => v.clone(),
            _ => return Err(OrmError { class: "BadMethodCallException", message: "ManyManyList::add() can't be called until a foreign ID is set".into(), result: None }),
        };
        let mut foreign_ids_to_add = foreign_ids;
        // Foreign key (or key for ID field if polymorphic)
        let foreign_key = self.manipulator.get_foreign_id_key();
        // Disabling sort improves performance
        for mut record in self.join_records(ds, item_id)? {
            if !extra_fields.is_empty() {
                for (field, value) in extra_fields {
                    record.set(ds, field, value.clone());
                }
                record.write(ds)?;
            }
            let foreign_id = record.get_field(&foreign_key).to_int();
            foreign_ids_to_add.retain(|i| *i != foreign_id);
        }
        // Check if any records remain to add
        if foreign_ids_to_add.is_empty() {
            return Ok(());
        }
        // Add item to relation: hasManyList->forForeignID($foreignIDsToAdd)->createDataObject($extraFields)
        let ids = ForeignId::from_ids(foreign_ids_to_add);
        let mut record = DataObject::create(ds, &self.manipulator.join_class);
        for (field, value) in extra_fields {
            record.set(ds, field, value.clone());
        }
        record.set(ds, &self.manipulator.local_key, PhpValue::Int(item_id));
        if self.manipulator.foreign_class == DATA_OBJECT {
            PolymorphicHasManyList::new(&self.manipulator.join_class, &self.manipulator.foreign_key, &self.manipulator.parent_class, None)?
                .for_foreign_id(ids)
                .add(ds, &mut record)?;
        } else {
            HasManyList::new(&self.manipulator.join_class, &self.manipulator.foreign_key).for_foreign_id(ids).add(ds, &mut record)?;
        }
        // Link the join object to the $item, as if it were queried from within this list
        if let Some(r) = record_item.as_deref_mut() {
            r.set_join(record.clone(), Some(&self.manipulator.get_join_alias()))?;
        }
        if let Some(cb) = &self.add_callbacks {
            match record_item.as_deref_mut() {
                Some(r) => cb.call(r),
                // the ID that was added
                None => cb.call(&DataObject::hydrated(&self.data_class, vec![("ID".into(), PhpValue::Int(item_id))])),
            }
        }
        Ok(())
    }

    /// getExtraFields(): the `db` config of the join class
    pub fn get_extra_fields(&self) -> Vec<(String, String)> {
        DataObjectSchema::spec(&self.manipulator.join_class).map(|s| s.db.iter().map(|(f, t)| (f.to_string(), t.to_string())).collect()).unwrap_or_default()
    }

    /// getJoinTable()
    pub fn get_join_table(&self) -> String {
        DataObjectSchema::table_name(&self.manipulator.join_class)
    }

    /// DataList::setByIDList($idList): add the new IDs, remove the ones not in the list
    pub fn set_by_id_list(&self, ds: &DataStore, ids: &[i64]) -> Result<(), OrmError> {
        let has = self.column_ids(ds)?;
        let mut items_to_delete = has.clone();
        for &id in ids {
            items_to_delete.retain(|h| *h != id);
            if id != 0 && !has.contains(&id) {
                self.add(ds, id)?;
            }
        }
        // Removing deleted items
        for id in items_to_delete {
            self.remove_by_id(ds, id)?;
        }
        Ok(())
    }
}
