//! `SilverStripe\ORM\ManyManyList` (framework/src/ORM/ManyManyList.php): the related records of a many_many (or belongs_many_many) relation through
//! its join table. column('ID'), add(), removeByID(), setByIDList() and removeAll() write the join table like
//! PHP, including the extra fields of the join table (many_many_extraFields).

use crate::orm::connect::database::{self, TableManipulation};
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::field_type::db_field::{set_field, DBField};
use crate::orm::data_object_schema::{DataObjectSchema, ManyManyComponent};
use crate::orm::queries::sql_conditional_expression::pred;
use crate::orm::queries::sql_delete::SQLDelete;
use crate::orm::queries::sql_expression::SQLExpressionTrait;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// `ManyManyList`: the related records of a many_many relation of one owner.
pub struct ManyManyList {
    /// the related class
    pub data_class: String,
    /// the join table
    pub join_table: String,
    /// the join table's key of the related records
    pub local_key: String,
    /// the join table's key of the owner
    pub foreign_key: String,
    /// the owner's ID
    pub foreign_id: i64,
    /// many_many_extraFields of the relation: field => spec
    pub extra_fields: Vec<(String, String)>,
}

impl ManyManyList {
    /// `$record->$name()` of a many_many / belongs_many_many relation (None: no such relation)
    pub fn for_relation(record: &DataObject, name: &str) -> Option<ManyManyList> {
        let c: ManyManyComponent = DataObjectSchema::many_many_component(record.class(), name)?;
        // the inverse of a `through` many_many is a ManyManyThroughList
        if c.relation_class != "SilverStripe\\ORM\\ManyManyList" {
            return None;
        }
        let extra_fields = DataObjectSchema::many_many_extra_fields_for_component(record.class(), name).unwrap_or_default();
        Some(ManyManyList::new(&c.child_class, &c.join, &c.child_field, &c.parent_field, extra_fields).for_foreign_id(record.id()))
    }

    /// __construct($dataClass, $joinTable, $localKey, $foreignKey, $extraFields)
    pub fn new(data_class: &str, join_table: &str, local_key: &str, foreign_key: &str, extra_fields: Vec<(String, String)>) -> ManyManyList {
        ManyManyList {
            data_class: data_class.into(),
            join_table: join_table.into(),
            local_key: local_key.into(),
            foreign_key: foreign_key.into(),
            foreign_id: 0,
            extra_fields,
        }
    }

    /// forForeignID($id)
    pub fn for_foreign_id(mut self, id: i64) -> ManyManyList {
        self.foreign_id = id;
        self
    }

    /// getJoinTable()
    pub fn get_join_table(&self) -> &str {
        &self.join_table
    }

    /// getLocalKey()
    pub fn get_local_key(&self) -> &str {
        &self.local_key
    }

    /// getForeignKey()
    pub fn get_foreign_key(&self) -> &str {
        &self.foreign_key
    }

    /// getExtraFields()
    pub fn get_extra_fields(&self) -> &Vec<(String, String)> {
        &self.extra_fields
    }

    /// foreignIDFilter() / foreignIDWriteFilter(): `["Join"."ForeignKey" => $id]`
    fn foreign_id_filter(&self) -> Option<(String, PhpValue)> {
        (self.foreign_id != 0).then(|| (format!("\"{}\".\"{}\"", self.join_table, self.foreign_key), PhpValue::Int(self.foreign_id)))
    }

    /// the table of the related class in the current reading stage (unregistered classes: their table name)
    fn data_table(&self, ds: &DataStore) -> String {
        if DataObjectSchema::spec(&self.data_class).is_some() {
            DataObjectSchema::stage_table(&DataObjectSchema::base_data_class(&self.data_class), ds.get_stage())
        } else {
            self.data_class.rsplit('\\').next().unwrap_or(&self.data_class).to_string()
        }
    }

    /// The DataList of the relation: the related class inner-joined to the join table on the local key,
    /// filtered by the foreign ID (ManyManyList::__construct() + foreignIDFilter())
    pub fn list(&self) -> crate::orm::data_list::DataList {
        let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(&self.data_class));
        let join = &self.join_table;
        let mut l = crate::orm::data_list::DataList::create(&self.data_class).inner_join(join, &format!("\"{join}\".\"{}\" = \"{base}\".\"ID\"", self.local_key), None);
        if let Some((col, id)) = self.foreign_id_filter() {
            l = l.where_(&format!("{col} = ?"), vec![id]);
        }
        l
    }

    /// `$list->sort(null)->column('ID')`: the related records that exist
    pub fn column_ids(&self, ds: &DataStore) -> Result<Vec<i64>, OrmError> {
        let (data, join) = (self.data_table(ds), &self.join_table);
        let sql = format!(
            "SELECT DISTINCT \"{data}\".\"ID\" FROM \"{data}\" INNER JOIN \"{join}\" ON \"{join}\".\"{local}\" = \"{data}\".\"ID\" WHERE (\"{join}\".\"{foreign}\" = ?)",
            local = self.local_key,
            foreign = self.foreign_key
        );
        let rows = ds.prepared(&sql, &[PhpValue::Int(self.foreign_id)])?;
        Ok(rows.into_iter().filter_map(|r| r.into_iter().next()).map(|(_, v)| v.to_int()).collect())
    }

    /// add($itemID): the join row through DB::manipulate() (update when it exists, else insert)
    pub fn add(&self, ds: &DataStore, item_id: i64) -> Result<(), OrmError> {
        self.add_with_extra_fields(ds, item_id, &[])
    }

    /// add($itemID, $extraFields): the extra fields of the relation that are given are written too
    pub fn add_with_extra_fields(&self, ds: &DataStore, item_id: i64, extra_fields: &[(String, PhpValue)]) -> Result<(), OrmError> {
        if item_id == 0 {
            return Err(OrmError::invalid_argument("ManyManyList::add() couldn't add this record"));
        }
        let Some((filter_key, filter_value)) = self.foreign_id_filter() else {
            return Err(OrmError { class: "BadMethodCallException", message: "ManyManyList::add() can't be called until a foreign ID is set".into(), result: None });
        };
        let join = &self.join_table;
        // Check for existing records for this item
        let mut query = SQLDelete::create(&format!("\"{join}\""), vec![pred(&filter_key, filter_value)])?;
        query.add_where(vec![pred(&format!("\"{join}\".\"{}\"", self.local_key), PhpValue::Int(item_id))])?;
        let has_existing = query.select_count(ds)? > 0;
        let write = self.add_manipulation(has_existing, item_id, extra_fields);
        database::manipulate(ds, &vec![write])?;
        Ok(())
    }

    /// The `$manipulation[$joinTable]` of add()
    fn add_manipulation(&self, has_existing: bool, item_id: i64, extra_fields: &[(String, PhpValue)]) -> TableManipulation {
        let join = &self.join_table;
        // Blank manipulation
        let mut write = TableManipulation {
            table: join.clone(),
            command: if has_existing { "update" } else { "insert" }.into(),
            ..Default::default()
        };
        if has_existing {
            write.where_ = vec![
                (format!("\"{join}\".\"{}\"", self.foreign_key), PhpValue::Int(self.foreign_id)),
                (format!("\"{join}\".\"{}\"", self.local_key), PhpValue::Int(item_id)),
            ];
        }
        if !extra_fields.is_empty() {
            // Write extra field to manipluation in the same way that DataObject::prepareManipulationTable writes fields
            for (field, spec) in &self.extra_fields {
                if let Some((_, value)) = extra_fields.iter().find(|(f, _)| f == field) {
                    DBField::create_field(spec, value.clone(), field).write_to_manipulation(&mut write.fields);
                }
            }
        }
        set_field(&mut write.fields, &self.local_key, PhpValue::Int(item_id));
        set_field(&mut write.fields, &self.foreign_key, PhpValue::Int(self.foreign_id));
        write
    }

    /// setExtraData($itemID, $data): update the extra fields of an existing join row
    pub fn set_extra_data(&self, ds: &DataStore, item_id: i64, data: &[(String, PhpValue)]) -> Result<(), OrmError> {
        if data.is_empty() {
            return Ok(());
        }
        let join = &self.join_table;
        let mut write = TableManipulation {
            table: join.clone(),
            command: "update".into(),
            where_: vec![
                (format!("\"{join}\".\"{}\"", self.foreign_key), PhpValue::Int(self.foreign_id)),
                (format!("\"{join}\".\"{}\"", self.local_key), PhpValue::Int(item_id)),
            ],
            ..Default::default()
        };
        for (field, value) in data {
            let Some((_, spec)) = self.extra_fields.iter().find(|(f, _)| f == field) else {
                return Err(OrmError::invalid_argument(format!("Field '{field}' is not defined in many_many_extraFields for this relationship")));
            };
            let field_object = DBField::create_field(spec, value.clone(), field);
            // every DBField of DBField::create_field() is scalarValueOnly() (no composites)
            if value.is_array() {
                return Err(OrmError::invalid_argument("ManyManyList::setExtraData: parameterised field assignments are disallowed"));
            }
            field_object.write_to_manipulation(&mut write.fields);
        }
        database::manipulate(ds, &vec![write])?;
        Ok(())
    }

    /// getExtraData($componentName, $itemID): the extra field values of the join row
    pub fn get_extra_data(&self, ds: &DataStore, item_id: i64) -> Result<Vec<(String, PhpValue)>, OrmError> {
        if self.extra_fields.is_empty() || item_id == 0 {
            return Ok(vec![]);
        }
        let Some((filter_key, filter_value)) = self.foreign_id_filter() else {
            return Err(OrmError { class: "BadMethodCallException", message: "Can't call ManyManyList::getExtraData() until a foreign ID is set".into(), result: None });
        };
        let join = &self.join_table;
        let columns: Vec<String> = self.extra_fields.iter().map(|(f, _)| format!("\"{f}\"")).collect();
        let sql = format!(
            "SELECT {}\n FROM \"{join}\"\n WHERE ({filter_key} = ?)\n AND (\"{join}\".\"{}\" = ?)",
            columns.join(", "),
            self.local_key
        );
        let rows = ds.prepared(&sql, &[filter_value, PhpValue::Int(item_id)])?;
        Ok(rows.into_iter().next().unwrap_or_default())
    }

    /// removeByID($itemID): delete the join row
    pub fn remove_by_id(&self, ds: &DataStore, item_id: i64) -> Result<(), OrmError> {
        let join = &self.join_table;
        let mut query = SQLDelete::create(&format!("\"{join}\""), vec![])?;
        query.set_where(vec![pred(&format!("\"{join}\".\"{}\"", self.foreign_key), PhpValue::Int(self.foreign_id))])?;
        query.add_where(vec![pred(&format!("\"{join}\".\"{}\"", self.local_key), PhpValue::Int(item_id))])?;
        query.execute(ds)?;
        Ok(())
    }

    /// DataList::setByIDList(): add the new IDs in the list's order, then remove the ones not mentioned
    pub fn set_by_id_list(&self, ds: &DataStore, ids: &[i64]) -> Result<(), OrmError> {
        let has = self.column_ids(ds)?;
        let mut to_delete = has.clone();
        for &id in ids {
            to_delete.retain(|h| *h != id);
            if id != 0 && !has.contains(&id) {
                self.add(ds, id)?;
            }
        }
        for id in to_delete {
            self.remove_by_id(ds, id)?;
        }
        Ok(())
    }

    /// removeAll(): delete the join rows of the owner whose related record is in the list
    pub fn remove_all(&self, ds: &DataStore) -> Result<(), OrmError> {
        let join = &self.join_table;
        let id_column = DataObjectSchema::sql_column_for_field(&self.data_class, "ID", "").map_err(OrmError::invalid_argument)?;
        let mut select = DataList::create(&self.data_class).get_finalised_query(Some(&id_column), ds.get_stage())?;
        select.set_select(&[]);
        select.select_field(&id_column, Some("ID"));
        select.set_order_by_pairs(vec![]);
        select.set_limit(None, 0).map_err(OrmError::db)?;
        select.set_distinct(false);
        let (sub_select, parameters) = select.sql();
        let mut delete = SQLDelete::default();
        delete.set_from_str(&format!("\"{join}\""));
        if let Some((k, v)) = self.foreign_id_filter() {
            delete.add_where(vec![pred(&k, v)])?;
        }
        let key = format!("\"{join}\".\"{}\" IN ({sub_select})", self.local_key);
        delete.add_where(vec![pred(&key, PhpValue::list(parameters))])?;
        delete.execute(ds)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_manipulation_with_extra_fields() {
        let extra = vec![("Note".to_string(), "Varchar(50)".to_string()), ("Sort".to_string(), "Int".to_string())];
        let l = ManyManyList::new("Member", "Group_Members", "MemberID", "GroupID", extra).for_foreign_id(3);
        let w = l.add_manipulation(true, 5, &[("Note".into(), PhpValue::str("hi")), ("Other".into(), PhpValue::str("x"))]);
        assert_eq!(w.command, "update");
        assert_eq!(w.where_.len(), 2);
        assert_eq!(w.fields, vec![("Note".to_string(), PhpValue::str("hi")), ("MemberID".into(), PhpValue::Int(5)), ("GroupID".into(), PhpValue::Int(3))]);
        let w = l.add_manipulation(false, 5, &[]);
        assert_eq!(w.command, "insert");
        assert!(w.where_.is_empty());
        assert_eq!(w.fields.len(), 2);
    }
}
