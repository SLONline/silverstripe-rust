//! SilverStripe\ORM\Queries\SQLDelete: `DELETE [tables] FROM … WHERE …`

use std::ops::{Deref, DerefMut};

use super::sql_conditional_expression::{array_merge, FromItem, Predicates, SQLConditionalExpression};
use super::sql_expression::{SQLExpression, SQLExpressionTrait};
use crate::orm::connect::db_query_builder::SQLQueryRef;
use crate::php_serialize::Key;

/// `SilverStripe\ORM\Queries\SQLDelete`: a DELETE query.
#[derive(Clone, Debug, Default)]
pub struct SQLDelete {
    /// The FROM and WHERE (the SQLConditionalExpression base).
    pub conditional: SQLConditionalExpression,
    delete: Vec<(Key, String)>,
}

impl Deref for SQLDelete {
    type Target = SQLConditionalExpression;
    fn deref(&self) -> &SQLConditionalExpression {
        &self.conditional
    }
}

impl DerefMut for SQLDelete {
    fn deref_mut(&mut self) -> &mut SQLConditionalExpression {
        &mut self.conditional
    }
}

impl SQLDelete {
    /// SQLDelete::create($from, $where) with a table string
    pub fn create(from: &str, where_: Predicates) -> Result<SQLDelete, String> {
        let mut q = SQLDelete::default();
        q.conditional.set_from_str(from);
        q.conditional.set_where(where_)?;
        Ok(q)
    }

    /// SQLDelete::create($from, $where, $delete) with a FROM array
    pub fn create_from(from: Vec<(Key, FromItem)>, where_: Predicates, delete: Vec<(Key, String)>) -> Result<SQLDelete, String> {
        let mut q = SQLDelete { conditional: SQLConditionalExpression::new(from, where_)?, delete: vec![] };
        q.set_delete(delete);
        Ok(q)
    }

    /// getDelete()
    pub fn get_delete(&self) -> &Vec<(Key, String)> {
        &self.delete
    }

    /// setDelete($tables) with an array
    pub fn set_delete(&mut self, tables: Vec<(Key, String)>) -> &mut Self {
        self.delete.clear();
        self.add_delete(tables)
    }

    /// addDelete($tables) with an array
    pub fn add_delete(&mut self, tables: Vec<(Key, String)>) -> &mut Self {
        array_merge(&mut self.delete, tables);
        self
    }

    /// addDelete($tables) with a string
    pub fn add_delete_str(&mut self, table: &str) -> &mut Self {
        if !table.is_empty() && table != "0" {
            array_merge(&mut self.delete, vec![(Key::Str(table.replace(['"', '`'], "")), table.to_string())]);
        }
        self
    }
}

impl SQLExpressionTrait for SQLDelete {
    fn expression(&self) -> &SQLExpression {
        &self.conditional.expression
    }

    fn expression_mut(&mut self) -> &mut SQLExpression {
        &mut self.conditional.expression
    }

    /// isEmpty()
    fn is_empty(&self) -> bool {
        self.conditional.is_empty()
    }

    fn query_ref(&self) -> SQLQueryRef<'_> {
        SQLQueryRef::Delete(self)
    }
}
