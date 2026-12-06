//! SilverStripe\ORM\Queries\SQLUpdate: `UPDATE table SET … WHERE …`

use std::ops::{Deref, DerefMut};

use super::sql_assignment_row::{Assignment, SQLAssignmentRow};
use super::sql_conditional_expression::{FromItem, Predicates, SQLConditionalExpression};
use super::sql_expression::{SQLExpression, SQLExpressionTrait};
use super::sql_write_expression::SQLWriteExpression;
use crate::orm::connect::db_query_builder::SQLQueryRef;
use crate::php_serialize::PhpValue;

/// `SilverStripe\ORM\Queries\SQLUpdate`: an UPDATE query.
#[derive(Clone, Debug, Default)]
pub struct SQLUpdate {
    /// The FROM and WHERE (the SQLConditionalExpression base).
    pub conditional: SQLConditionalExpression,
    assignment: SQLAssignmentRow,
}

impl Deref for SQLUpdate {
    type Target = SQLConditionalExpression;
    fn deref(&self) -> &SQLConditionalExpression {
        &self.conditional
    }
}

impl DerefMut for SQLUpdate {
    fn deref_mut(&mut self) -> &mut SQLConditionalExpression {
        &mut self.conditional
    }
}

impl SQLUpdate {
    /// SQLUpdate::create($table, $assignment, $where)
    pub fn create(table: &str, assignment: Vec<(String, PhpValue)>, where_: Predicates) -> Result<SQLUpdate, String> {
        let mut q = SQLUpdate { conditional: SQLConditionalExpression::new(vec![], where_)?, assignment: SQLAssignmentRow::default() };
        q.set_table(table);
        q.set_assignments(assignment)?;
        Ok(q)
    }

    /// setTable($table)
    pub fn set_table(&mut self, table: &str) -> &mut Self {
        self.conditional.set_from_str(table);
        self
    }

    /// getTable(): reset($this->from)
    pub fn get_table(&self) -> Option<&FromItem> {
        self.conditional.from.first().map(|(_, v)| v)
    }

    /// clear()
    pub fn clear(&mut self) -> &mut Self {
        self.assignment.clear();
        self
    }
}

impl SQLWriteExpression for SQLUpdate {
    fn add_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String> {
        self.assignment.add_assignments(assignments)?;
        Ok(self)
    }

    fn set_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String> {
        self.assignment.set_assignments(assignments)?;
        Ok(self)
    }

    fn get_assignments(&mut self) -> Vec<(String, Assignment)> {
        self.assignment.get_assignments().clone()
    }

    fn assign(&mut self, field: &str, value: PhpValue) -> Result<&mut Self, String> {
        self.assignment.assign(field, value)?;
        Ok(self)
    }

    fn assign_sql(&mut self, field: &str, sql: &str) -> Result<&mut Self, String> {
        self.assignment.assign_sql(field, sql)?;
        Ok(self)
    }
}

impl SQLExpressionTrait for SQLUpdate {
    fn expression(&self) -> &SQLExpression {
        &self.conditional.expression
    }

    fn expression_mut(&mut self) -> &mut SQLExpression {
        &mut self.conditional.expression
    }

    /// isEmpty()
    fn is_empty(&self) -> bool {
        self.assignment.is_empty() || self.conditional.is_empty()
    }

    fn query_ref(&self) -> SQLQueryRef<'_> {
        SQLQueryRef::Update(self)
    }
}

impl SQLUpdate {
    /// The assignment row (DBQueryBuilder::buildUpdateFragment reads it)
    pub fn assignments(&self) -> &Vec<(String, Assignment)> {
        self.assignment.get_assignments()
    }
}
