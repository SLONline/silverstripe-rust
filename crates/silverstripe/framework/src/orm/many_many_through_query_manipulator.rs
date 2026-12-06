//! `SilverStripe\ORM\ManyManyThroughQueryManipulator` – the DataQueryManipulator of a ManyManyThroughList:
//! inner joins the (already finalised) query of the join records, selecting their columns as
//! `{JoinTable}_{Column}`.

use std::cell::RefCell;

use crate::orm::data_list::DataList;
use crate::orm::data_query::DataQuery;
use crate::orm::data_object::OrmError;
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::orm::data_query_manipulator::DataQueryManipulator;
use crate::orm::has_many_list::HasManyList;
use crate::orm::polymorphic_has_many_list::PolymorphicHasManyList;
use crate::orm::queries::sql_select::SQLSelect;
use crate::orm::relation_list::ForeignId;
use crate::orm::Stage;

/// the placeholder the join subquery replaces after augmentSQL(), so it is not rewritten twice
const SUBQUERY: &str = "SELECT $$_SUBQUERY_$$";

/// Joins the join records of a many_many through relation into the query of the related records.
#[derive(Debug)]
pub struct ManyManyThroughQueryManipulator {
    /// the `through` class
    pub join_class: String,
    /// the join class's key of the related record (`{to}ID`)
    pub local_key: String,
    /// the join class's has_one to the owner (`from`)
    pub foreign_key: String,
    /// the class of that has_one (DataObject for a polymorphic one)
    pub foreign_class: String,
    /// the owner's class
    pub parent_class: String,
    /// `Foreign.JoinTableSQL`: set by beforeGetFinalisedQuery(), used by afterGetFinalisedQuery()
    join_table_sql: RefCell<Option<String>>,
}

impl ManyManyThroughQueryManipulator {
    /// __construct($joinClass, $localKey, $foreignKey, $foreignClass, $parentClass)
    pub fn new(join_class: &str, local_key: &str, foreign_key: &str, foreign_class: &str, parent_class: &str) -> Self {
        ManyManyThroughQueryManipulator {
            join_class: join_class.into(),
            local_key: local_key.into(),
            foreign_key: foreign_key.into(),
            foreign_class: foreign_class.into(),
            parent_class: parent_class.into(),
            join_table_sql: RefCell::new(None),
        }
    }

    /// getForeignIDKey()
    pub fn get_foreign_id_key(&self) -> String {
        if self.foreign_class == DATA_OBJECT {
            format!("{}ID", self.foreign_key)
        } else {
            self.foreign_key.clone()
        }
    }

    /// getForeignClassKey()
    pub fn get_foreign_class_key(&self) -> Option<String> {
        (self.foreign_class == DATA_OBJECT).then(|| format!("{}Class", self.foreign_key))
    }

    /// getJoinAlias()
    pub fn get_join_alias(&self) -> String {
        DataObjectSchema::table_name(&self.join_class)
    }

    /// getParentRelationship($query): the join records of the owner(s) in `Foreign.ID`
    pub fn get_parent_relationship(&self, list: &DataQuery) -> Result<DataList, OrmError> {
        let foreign_id = list.get_query_param("Foreign.ID").map(parse_foreign_id);
        let mut join_list = if self.foreign_class == DATA_OBJECT {
            let mut l = PolymorphicHasManyList::new(&self.join_class, &self.foreign_key, &self.parent_class, None)?;
            if let Some(id) = foreign_id.filter(|id| !id.is_empty()) {
                l = l.for_foreign_id(id);
            }
            l.list()?
        } else {
            let mut l = HasManyList::new(&self.join_class, &self.foreign_key);
            if let Some(id) = foreign_id.filter(|id| !id.is_empty()) {
                l = l.for_foreign_id(id);
            }
            l.list()?
        };
        // extractInheritableQueryParameters(): the query params without the `Foreign.` ones
        for (k, v) in list.query_params() {
            if !k.to_lowercase().starts_with("foreign.") {
                join_list = join_list.set_data_query_param(k, v);
            }
        }
        Ok(join_list)
    }
}

/// a `Foreign.ID` query param: one ID or a comma separated list
fn parse_foreign_id(v: &str) -> ForeignId {
    let ids: Vec<i64> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
    if ids.len() == 1 { ForeignId::One(ids[0]) } else { ForeignId::Many(ids) }
}

impl DataQueryManipulator for ManyManyThroughQueryManipulator {
    fn before_get_finalised_query(&self, list: &DataQuery, stage: Stage, query: &mut SQLSelect) -> Result<(), OrmError> {
        // Get metadata and SQL from join table
        let join_query = self.get_parent_relationship(list)?.get_finalised_query(None, stage)?;
        let (join_table_sql, join_table_parameters) = join_query.sql();
        let join_table_alias = self.get_join_alias();
        // Get fields to join on
        let base_class = DataObjectSchema::base_data_class(list.data_class());
        let child_field = DataObjectSchema::sql_column_for_field(&base_class, "ID", "").map_err(OrmError::invalid_argument)?;
        // Add select fields
        for (column, _) in join_query.get_select() {
            query.select_field(&format!("\"{join_table_alias}\".\"{column}\""), Some(&format!("{join_table_alias}_{column}")));
        }
        // Apply join and record sql for later insertion (at end of replacements)
        query.add_inner_join(
            &format!("({SUBQUERY})"),
            &format!("\"{join_table_alias}\".\"{}\" = {child_field}", self.local_key),
            Some(&join_table_alias),
            20,
            join_table_parameters,
        );
        *self.join_table_sql.borrow_mut() = Some(join_table_sql);
        Ok(())
    }

    fn after_get_finalised_query(&self, _list: &DataQuery, query: &mut SQLSelect) {
        // Inject final replacement after manipulation has been performed on the base dataquery
        if let Some(sql) = self.join_table_sql.borrow_mut().take() {
            query.cond.expression.replace_text(SUBQUERY, &sql);
        }
    }
}
