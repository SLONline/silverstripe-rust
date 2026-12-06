//! `SilverStripe\ORM\UnsavedRelationList` (framework/src/ORM/UnsavedRelationList.php): the has_many / many_many list of a record that has no ID yet.
//! It keeps the added IDs (or unsaved objects) and their extra fields until DataObject::writeRelations()
//! moves them into the real list (changeToList()).

use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::has_many_list::HasManyList;
use crate::orm::many_many_list::ManyManyList;
use crate::orm::relation::Relation;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// One `$this->items` entry: an ID, or a record without an ID
#[derive(Clone, Debug)]
pub enum UnsavedItem {
    /// the ID of a saved record
    Id(i64),
    /// a record without an ID
    Object(Box<DataObject>),
}

/// The real list an UnsavedRelationList is changed to
pub enum RelationTarget<'a> {
    /// a has_many list
    HasMany(&'a HasManyList),
    /// a many_many list
    ManyMany(&'a ManyManyList),
}

/// `UnsavedRelationList`: the items added to a relation of an unsaved record.
#[derive(Clone, Debug)]
pub struct UnsavedRelationList {
    base_class: String,
    relation_name: String,
    data_class: String,
    items: Vec<UnsavedItem>,
    extra_fields: Vec<Option<Vec<(String, PhpValue)>>>,
}

impl UnsavedRelationList {
    /// __construct($baseClass, $relationName, $dataClass)
    pub fn new(base_class: &str, relation_name: &str, data_class: &str) -> UnsavedRelationList {
        UnsavedRelationList {
            base_class: base_class.into(),
            relation_name: relation_name.into(),
            data_class: data_class.into(),
            items: vec![],
            extra_fields: vec![],
        }
    }

    /// The owner class (`$baseClass`)
    pub fn base_class(&self) -> &str {
        &self.base_class
    }

    /// The relation name (`$relationName`)
    pub fn relation_name(&self) -> &str {
        &self.relation_name
    }

    /// dataClass()
    pub fn data_class(&self) -> &str {
        &self.data_class
    }

    /// add($item, $extraFields)
    pub fn add(&mut self, item: UnsavedItem, extra_fields: Option<Vec<(String, PhpValue)>>) -> Result<(), OrmError> {
        self.push(item, extra_fields)
    }

    /// push($item, $extraFields): a saved object is kept by its ID
    pub fn push(&mut self, item: UnsavedItem, extra_fields: Option<Vec<(String, PhpValue)>>) -> Result<(), OrmError> {
        let item = match item {
            UnsavedItem::Object(o) => {
                if !DataObjectSchema::ancestry(o.class()).iter().any(|c| *c == self.data_class) {
                    return Err(OrmError::invalid_argument(format!("UnsavedRelationList::add() expecting a {} object, or ID value", self.data_class)));
                }
                if o.id() != 0 {
                    UnsavedItem::Id(o.id())
                } else {
                    UnsavedItem::Object(o)
                }
            }
            id => id,
        };
        self.extra_fields.push(extra_fields);
        self.items.push(item);
        Ok(())
    }

    /// changeToList(RelationList $list): add every item (and its extra fields) to the saved relation
    pub fn change_to_list(&self, ds: &DataStore, list: RelationTarget<'_>) -> Result<(), OrmError> {
        for (i, item) in self.items.iter().enumerate() {
            let extra = self.extra_fields.get(i).cloned().flatten().unwrap_or_default();
            match (&list, item) {
                (RelationTarget::HasMany(l), UnsavedItem::Id(id)) => l.add_by_id(ds, *id)?,
                (RelationTarget::HasMany(l), UnsavedItem::Object(o)) => l.add(ds, &mut o.as_ref().clone())?,
                (RelationTarget::ManyMany(l), UnsavedItem::Id(id)) => l.add_with_extra_fields(ds, *id, &extra)?,
                (RelationTarget::ManyMany(l), UnsavedItem::Object(o)) => {
                    // ManyManyList::add(): ensure the record is saved
                    let mut o = o.as_ref().clone();
                    if !o.is_in_db() {
                        o.write(ds)?;
                    }
                    l.add_with_extra_fields(ds, o.id(), &extra)?
                }
            }
        }
        Ok(())
    }

    fn item_object(&self, ds: &DataStore, i: usize) -> Result<Option<DataObject>, OrmError> {
        let mut item = match &self.items[i] {
            UnsavedItem::Id(id) => DataList::create(&self.data_class).set_use_cache(true).by_id(ds, *id)?,
            UnsavedItem::Object(o) => Some(o.as_ref().clone()),
        };
        if let (Some(o), Some(Some(extra))) = (item.as_mut(), self.extra_fields.get(i)) {
            for (k, v) in extra {
                o.set_field(k, v.clone());
            }
        }
        Ok(item)
    }

    /// toArray(): the records (IDs loaded), with their extra fields applied
    pub fn to_vec(&self, ds: &DataStore) -> Result<Vec<Option<DataObject>>, OrmError> {
        (0..self.items.len()).map(|i| self.item_object(ds, i)).collect()
    }

    /// count()
    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// addMany($items)
    pub fn add_many(&mut self, items: Vec<UnsavedItem>) -> Result<&mut Self, OrmError> {
        for item in items {
            self.add(item, None)?;
        }
        Ok(self)
    }

    /// removeAll()
    pub fn remove_all(&mut self) {
        self.items.clear();
        self.extra_fields.clear();
    }

    /// removeMany($items): array_diff over the IDs (the extra fields stay as they are)
    pub fn remove_many(&mut self, ids: &[i64]) -> &mut Self {
        self.items.retain(|i| !matches!(i, UnsavedItem::Id(id) if ids.contains(id)));
        self
    }

    /// removeDuplicates(): array_unique over the IDs
    pub fn remove_duplicates(&mut self) {
        let mut seen = vec![];
        self.items.retain(|i| match i {
            UnsavedItem::Id(id) if seen.contains(id) => false,
            UnsavedItem::Id(id) => {
                seen.push(*id);
                true
            }
            UnsavedItem::Object(_) => true,
        });
    }

    /// first()
    pub fn first(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        if self.items.is_empty() { Ok(None) } else { self.item_object(ds, 0) }
    }

    /// last()
    pub fn last(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        if self.items.is_empty() { Ok(None) } else { self.item_object(ds, self.items.len() - 1) }
    }

    /// column($colName) over toArray()
    pub fn column(&self, ds: &DataStore, col: &str) -> Result<Vec<PhpValue>, OrmError> {
        Ok(self.to_vec(ds)?.into_iter().map(|o| o.map(|o| o.get_field(col)).unwrap_or(PhpValue::Null)).collect())
    }

    /// columnUnique($colName)
    pub fn column_unique(&self, ds: &DataStore, col: &str) -> Result<Vec<PhpValue>, OrmError> {
        let mut out: Vec<PhpValue> = vec![];
        for v in self.column(ds, col)? {
            if !out.iter().any(|o| o.loose_eq(&v)) {
                out.push(v);
            }
        }
        Ok(out)
    }

    /// forForeignID($id): the owner's real relation list for that ID
    pub fn for_foreign_id(&self, id: i64) -> Option<RelationListFor> {
        let mut owner = DataObject::hydrated(&self.base_class, vec![]);
        owner.set_field("ID", PhpValue::Int(id));
        if let Some(l) = HasManyList::for_relation(&owner, &self.relation_name) {
            return Some(RelationListFor::HasMany(l));
        }
        ManyManyList::for_relation(&owner, &self.relation_name).map(RelationListFor::ManyMany)
    }
}

/// The list forForeignID() returns
pub enum RelationListFor {
    /// a has_many list
    HasMany(HasManyList),
    /// a many_many list
    ManyMany(ManyManyList),
}

impl Relation for UnsavedRelationList {
    /// setByIDList($idList)
    fn set_by_id_list(&mut self, _ds: &DataStore, ids: &[i64]) -> Result<(), OrmError> {
        self.remove_all();
        self.add_many(ids.iter().map(|i| UnsavedItem::Id(*i)).collect())?;
        Ok(())
    }

    /// getIDList(): the unique non-empty IDs
    fn get_id_list(&self, _ds: &DataStore) -> Result<Vec<i64>, OrmError> {
        let mut out = vec![];
        for i in &self.items {
            let id = match i {
                UnsavedItem::Id(id) => *id,
                UnsavedItem::Object(o) => o.id(),
            };
            if id != 0 && !out.contains(&id) {
                out.push(id);
            }
        }
        Ok(out)
    }
}
