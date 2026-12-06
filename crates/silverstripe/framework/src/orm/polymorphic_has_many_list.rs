//! `SilverStripe\ORM\PolymorphicHasManyList` (framework/src/ORM/PolymorphicHasManyList.php): a has_many through a polymorphic has_one
//! (`{Field}ID` + `{Field}Class`, optionally `{Field}Relation`): the list is also restricted to the
//! owner class and its subclasses, add() writes the class (and relation) column too.

use std::ops::{Deref, DerefMut};

use crate::core::convert;
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::has_many_list::HasManyList;
use crate::orm::relation_list::ForeignId;
use crate::orm::relation_list::RelationList;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// `PolymorphicHasManyList`: a `HasManyList` that also filters and writes the owner's class column.
#[derive(Clone, Default)]
pub struct PolymorphicHasManyList {
    /// the parent `HasManyList` (PHP inheritance; also reached through `Deref`)
    pub has_many: HasManyList,
    class_foreign_key: String,
    relation_foreign_key: String,
    /// `Foreign.Class` query param
    foreign_class: String,
    /// `Foreign.Relation` query param
    foreign_relation: Option<String>,
}

impl Deref for PolymorphicHasManyList {
    type Target = HasManyList;
    fn deref(&self) -> &HasManyList {
        &self.has_many
    }
}

impl DerefMut for PolymorphicHasManyList {
    fn deref_mut(&mut self) -> &mut HasManyList {
        &mut self.has_many
    }
}

impl PolymorphicHasManyList {
    /// __construct($dataClass, $foreignField, $foreignClass, $foreignRelation)
    pub fn new(data_class: &str, foreign_field: &str, foreign_class: &str, foreign_relation: Option<&str>) -> Result<Self, OrmError> {
        let mut has_many = HasManyList::new(data_class, &format!("{foreign_field}ID"));
        let class_foreign_key = format!("{foreign_field}Class");
        let relation_foreign_key = format!("{foreign_field}Relation");
        if let Some(rel) = foreign_relation {
            let column = DataObjectSchema::sql_column_for_field(data_class, &relation_foreign_key, "").map_err(OrmError::invalid_argument)?;
            has_many.wheres.push((format!("{column} = ?"), vec![PhpValue::str(rel)]));
        }
        let class_names: Vec<String> = DataObjectSchema::subclasses_for(foreign_class).iter().map(|c| convert::raw2sql(c, false)).collect();
        let column = DataObjectSchema::sql_column_for_field(data_class, &class_foreign_key, "").map_err(OrmError::invalid_argument)?;
        has_many.wheres.push((format!("{column} IN ('{}')", class_names.join("', '")), vec![]));
        Ok(PolymorphicHasManyList {
            has_many,
            class_foreign_key,
            relation_foreign_key,
            foreign_class: foreign_class.into(),
            foreign_relation: foreign_relation.map(str::to_string),
        })
    }

    /// forForeignID($id)
    pub fn for_foreign_id(mut self, id: ForeignId) -> Self {
        self.has_many = self.has_many.for_foreign_id(id);
        self
    }

    /// getForeignClass()
    pub fn get_foreign_class(&self) -> &str {
        &self.foreign_class
    }

    /// getForeignRelation()
    pub fn get_foreign_relation(&self) -> Option<&str> {
        self.foreign_relation.as_deref()
    }

    /// getForeignClassKey()
    pub fn get_foreign_class_key(&self) -> &str {
        &self.class_foreign_key
    }

    /// getForeignRelationKey()
    pub fn get_foreign_relation_key(&self) -> &str {
        &self.relation_foreign_key
    }

    /// add($itemID)
    pub fn add_by_id(&self, ds: &DataStore, id: i64) -> Result<(), OrmError> {
        match DataList::create(&self.data_class).by_id(ds, id)? {
            Some(mut item) => self.add(ds, &mut item),
            None => Err(OrmError { class: "Error", message: format!("Attempt to assign property \"{}\" on null", self.get_foreign_key()), result: None }),
        }
    }

    /// add($item): foreign ID, class (and relation) columns, then write (no add callbacks)
    pub fn add(&self, ds: &DataStore, item: &mut DataObject) -> Result<(), OrmError> {
        if !self.is_data_class(item) {
            return Err(OrmError::invalid_argument(format!("PolymorphicHasManyList::add() expecting a {} object, or ID value", self.data_class)));
        }
        // user_error(…, E_USER_WARNING) and return
        let foreign_id = match self.get_foreign_id() {
            Some(ForeignId::One(id)) if *id != 0 => *id,
            _ => return Ok(()),
        };
        item.set_field(self.get_foreign_key(), PhpValue::Int(foreign_id));
        item.set_field(&self.class_foreign_key, PhpValue::str(&self.foreign_class));
        if let Some(rel) = self.foreign_relation.as_deref().filter(|r| !r.is_empty() && *r != "0") {
            item.set_field(&self.relation_foreign_key, PhpValue::str(rel));
        }
        item.write(ds)?;
        Ok(())
    }

    /// removeByID($itemID)
    pub fn remove_by_id(&self, ds: &DataStore, id: i64) -> Result<(), OrmError> {
        match self.by_id(ds, id)? {
            Some(mut item) => self.remove(ds, &mut item),
            None => Err(OrmError::invalid_argument(format!("HasManyList::remove() expecting a {} object, or ID", self.data_class))),
        }
    }

    /// remove($item): only an item that points at this owner class, relation and ID is unlinked
    pub fn remove(&self, ds: &DataStore, item: &mut DataObject) -> Result<(), OrmError> {
        if !self.is_data_class(item) {
            return Err(OrmError::invalid_argument(format!("HasManyList::remove() expecting a {} object, or ID", self.data_class)));
        }
        let class_value = item.get_field(&self.class_foreign_key).to_php_string().to_lowercase();
        if !DataObjectSchema::subclasses_for(&self.foreign_class).iter().any(|c| c.to_lowercase() == class_value) {
            return Ok(());
        }
        let actual = item.get_field(&self.relation_foreign_key);
        let actual = (!actual.is_null()).then(|| actual.to_php_string());
        if !relation_matches(actual.as_deref(), self.foreign_relation.as_deref()) {
            return Ok(());
        }
        let current = item.get_field(self.get_foreign_key());
        let matches = match self.get_foreign_id() {
            None => true,
            Some(f) if f.is_empty() => true,
            Some(ForeignId::One(i)) => PhpValue::Int(*i).loose_eq(&current),
            Some(ForeignId::Many(ids)) => ids.iter().any(|i| PhpValue::Int(*i).loose_eq(&current)),
        };
        if matches {
            if self.foreign_relation.as_deref().is_some_and(|r| !r.is_empty() && r != "0") {
                item.set_field(&self.relation_foreign_key, PhpValue::Null);
            }
            item.set_field(self.get_foreign_key(), PhpValue::Null);
            item.set_field(&self.class_foreign_key, PhpValue::Null);
            item.write(ds)?;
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

/// relationMatches(): both empty, or the same
fn relation_matches(actual: Option<&str>, expected: Option<&str>) -> bool {
    let empty = |s: Option<&str>| s.is_none_or(|s| s.is_empty() || s == "0");
    (empty(actual) && empty(expected)) || actual == expected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relation_match() {
        assert!(relation_matches(None, Some("")));
        assert!(relation_matches(Some("Images"), Some("Images")));
        assert!(!relation_matches(Some("Images"), None));
        assert!(!relation_matches(None, Some("Files")));
    }
}
