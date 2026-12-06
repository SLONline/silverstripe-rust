//! `SilverStripe\ORM\HasManyList` (framework/src/ORM/HasManyList.php): the records of a has_many relation, kept by their foreign key column.
//! add() sets the key and writes the record, remove() clears it.

use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::relation::Relation;
use crate::orm::relation_list::{prepare_foreign_ids_for_where_in_clause, CallbackList, ForeignId, RelationList};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// `HasManyList`: the records of a has_many relation.
#[derive(Clone, Default)]
pub struct HasManyList {
    /// the related class
    pub data_class: String,
    foreign_key: String,
    foreign_id: Option<ForeignId>,
    /// further `$this->dataQuery->where()` conditions (PolymorphicHasManyList)
    pub(crate) wheres: Vec<(String, Vec<PhpValue>)>,
    /// addCallbacks(): called with each added item
    add_callbacks: Option<CallbackList<DataObject>>,
    /// removeCallbacks(): called with the removed IDs
    remove_callbacks: Option<CallbackList<[i64]>>,
}

impl HasManyList {
    /// __construct($dataClass, $foreignKey)
    pub fn new(data_class: &str, foreign_key: &str) -> HasManyList {
        HasManyList { data_class: data_class.into(), foreign_key: foreign_key.into(), ..Default::default() }
    }

    /// `$record->$name()` of a has_many relation: the list for the record's ID (None: no such relation)
    pub fn for_relation(record: &DataObject, name: &str) -> Option<HasManyList> {
        let (class, key) = DataObjectSchema::has_many_component(record.class(), name)?;
        Some(HasManyList::new(&class, &key).for_foreign_id(ForeignId::One(record.id())))
    }

    /// getForeignKey()
    pub fn get_foreign_key(&self) -> &str {
        &self.foreign_key
    }

    /// forForeignID($id)
    pub fn for_foreign_id(mut self, id: ForeignId) -> HasManyList {
        self.foreign_id = Some(id);
        self
    }

    /// addCallbacks()
    pub fn add_callbacks(&mut self) -> &mut CallbackList<DataObject> {
        self.add_callbacks.get_or_insert_with(CallbackList::default)
    }

    /// removeCallbacks()
    pub fn remove_callbacks(&mut self) -> &mut CallbackList<[i64]> {
        self.remove_callbacks.get_or_insert_with(CallbackList::default)
    }

    /// The DataList with the `Foreign.Filter` where clause
    pub fn list(&self) -> Result<DataList, OrmError> {
        let mut list = DataList::create(&self.data_class);
        for (predicate, params) in &self.wheres {
            list = list.where_(predicate, params.clone());
        }
        if let Some((predicate, params)) = self.foreign_id_filter(self.foreign_id.as_ref())? {
            list = list.where_(&predicate, params);
        }
        Ok(list)
    }

    /// The related records
    pub fn to_vec(&self, ds: &DataStore) -> Result<Vec<DataObject>, OrmError> {
        self.list()?.to_vec(ds)
    }

    /// count()
    pub fn count(&self, ds: &DataStore) -> Result<i64, OrmError> {
        self.list()?.count(ds)
    }

    /// byID($id)
    pub fn by_id(&self, ds: &DataStore, id: i64) -> Result<Option<DataObject>, OrmError> {
        self.list()?.by_id(ds, id)
    }

    /// `$list->sort(null)->column('ID')`
    pub fn column_ids(&self, ds: &DataStore) -> Result<Vec<i64>, OrmError> {
        Ok(self.to_vec(ds)?.iter().map(|o| o.id()).collect())
    }

    pub(crate) fn is_data_class(&self, item: &DataObject) -> bool {
        DataObjectSchema::ancestry(item.class()).iter().any(|c| *c == self.data_class)
    }

    /// add($itemID)
    pub fn add_by_id(&self, ds: &DataStore, id: i64) -> Result<(), OrmError> {
        match DataList::create(&self.data_class).by_id(ds, id)? {
            Some(mut item) => self.add(ds, &mut item),
            // PHP Error: the property assignment on the missing record
            None => Err(OrmError { class: "Error", message: "Attempt to assign property \"".to_string() + &self.foreign_key + "\" on null", result: None }),
        }
    }

    /// add($item): point the record's foreign key at the owner and write it
    pub fn add(&self, ds: &DataStore, item: &mut DataObject) -> Result<(), OrmError> {
        if !self.is_data_class(item) {
            return Err(OrmError::invalid_argument(format!("HasManyList::add() expecting a {} object, or ID value", self.data_class)));
        }
        // user_error(…, E_USER_WARNING) and return
        let foreign_id = match &self.foreign_id {
            Some(ForeignId::One(id)) if *id != 0 => *id,
            _ => return Ok(()),
        };
        item.set_field(&self.foreign_key, PhpValue::Int(foreign_id));
        item.write(ds)?;
        if let Some(cb) = &self.add_callbacks {
            cb.call(item);
        }
        Ok(())
    }

    /// removeByID($itemID)
    pub fn remove_by_id(&self, ds: &DataStore, id: i64) -> Result<(), OrmError> {
        match self.by_id(ds, id)? {
            Some(mut item) => self.remove(ds, &mut item),
            None => Err(OrmError::invalid_argument(format!("HasManyList::remove() expecting a {} object, or ID", self.data_class))),
        }
    }

    /// remove($item): clear the foreign key when it points at this list's owner
    pub fn remove(&self, ds: &DataStore, item: &mut DataObject) -> Result<(), OrmError> {
        if !self.is_data_class(item) {
            return Err(OrmError::invalid_argument(format!("HasManyList::remove() expecting a {} object, or ID", self.data_class)));
        }
        let current = item.get_field(&self.foreign_key);
        let matches = match &self.foreign_id {
            None => true,
            Some(f) if f.is_empty() => true,
            Some(ForeignId::Many(ids)) => ids.iter().any(|i| PhpValue::Int(*i).loose_eq(&current)),
            Some(ForeignId::One(i)) => PhpValue::Int(*i).loose_eq(&current),
        };
        if matches {
            item.set_field(&self.foreign_key, PhpValue::Null);
            item.write(ds)?;
        }
        if let Some(cb) = &self.remove_callbacks {
            cb.call(&[item.id()]);
        }
        Ok(())
    }

    /// removeMany($idList)
    pub fn remove_many(&self, ds: &DataStore, ids: &[i64]) -> Result<(), OrmError> {
        for id in ids {
            self.remove_by_id(ds, *id)?;
        }
        Ok(())
    }

    /// removeAll()
    pub fn remove_all(&self, ds: &DataStore) -> Result<(), OrmError> {
        for mut item in self.to_vec(ds)? {
            self.remove(ds, &mut item)?;
        }
        Ok(())
    }
}

impl RelationList for HasManyList {
    fn get_foreign_id(&self) -> Option<&ForeignId> {
        self.foreign_id.as_ref()
    }

    fn foreign_id_filter(&self, id: Option<&ForeignId>) -> Result<Option<(String, Vec<PhpValue>)>, String> {
        let id = id.or(self.foreign_id.as_ref());
        let key = DataObjectSchema::sql_column_for_field(&self.data_class, &self.foreign_key, "").map_err(|e| format!("InvalidArgumentException: {e}"))?;
        Ok(match id {
            Some(ForeignId::Many(ids)) => {
                let vals: Vec<PhpValue> = ids.iter().map(|i| PhpValue::Int(*i)).collect();
                let in_ = prepare_foreign_ids_for_where_in_clause(&vals);
                let params = if in_.contains('?') { vals } else { vec![] };
                Some((format!("{key} IN ({in_})"), params))
            }
            Some(ForeignId::One(i)) => Some((format!("{key} = ?"), vec![PhpValue::Int(*i)])),
            None => None,
        })
    }
}

impl Relation for HasManyList {
    /// DataList::setByIDList(): add the new IDs, remove the ones not mentioned
    fn set_by_id_list(&mut self, ds: &DataStore, ids: &[i64]) -> Result<(), OrmError> {
        let has = self.column_ids(ds)?;
        let mut to_delete = has.clone();
        for &id in ids {
            to_delete.retain(|h| *h != id);
            if id != 0 && !has.contains(&id) {
                self.add_by_id(ds, id)?;
            }
        }
        self.remove_many(ds, &to_delete)
    }

    fn get_id_list(&self, ds: &DataStore) -> Result<Vec<i64>, OrmError> {
        self.column_ids(ds)
    }
}
