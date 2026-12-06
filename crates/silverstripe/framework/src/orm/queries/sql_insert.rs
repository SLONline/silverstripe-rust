//! SilverStripe\ORM\Queries\SQLInsert: `INSERT INTO table (cols) VALUES (…), (…)`

use super::sql_assignment_row::{Assignment, SQLAssignmentRow};
use super::sql_expression::{SQLExpression, SQLExpressionTrait};
use super::sql_write_expression::SQLWriteExpression;
use crate::orm::connect::db_query_builder::SQLQueryRef;
use crate::php_serialize::PhpValue;

/// `SilverStripe\ORM\Queries\SQLInsert`: an INSERT query with one or more rows.
#[derive(Clone, Debug, Default)]
pub struct SQLInsert {
    /// The text replacements (the SQLExpression base).
    pub expression: SQLExpression,
    rows: Vec<SQLAssignmentRow>,
    into: Option<String>,
}

impl SQLInsert {
    /// SQLInsert::create($into, $assignments)
    pub fn create(into: Option<&str>, assignments: Vec<(String, PhpValue)>) -> Result<SQLInsert, String> {
        let mut q = SQLInsert::default();
        q.set_into(into);
        if !assignments.is_empty() {
            q.set_assignments(assignments)?;
        }
        Ok(q)
    }

    /// setInto($into)
    pub fn set_into(&mut self, into: Option<&str>) -> &mut Self {
        self.into = into.map(str::to_string);
        self
    }

    /// getInto()
    pub fn get_into(&self) -> Option<&str> {
        self.into.as_deref()
    }

    /// addRow($data): an empty current row is replaced
    pub fn add_row(&mut self, data: SQLAssignmentRow) -> &mut Self {
        if self.rows.last().is_some_and(|r| r.is_empty()) {
            self.rows.pop();
        }
        self.rows.push(data);
        self
    }

    /// addRow(array $data)
    pub fn add_row_values(&mut self, data: Vec<(String, PhpValue)>) -> Result<&mut Self, String> {
        let row = SQLAssignmentRow::new(data)?;
        Ok(self.add_row(row))
    }

    /// getRows()
    pub fn get_rows(&self) -> &Vec<SQLAssignmentRow> {
        &self.rows
    }

    /// getColumns(): array_unique of every row's columns
    pub fn get_columns(&self) -> Vec<String> {
        let mut columns: Vec<String> = vec![];
        for row in &self.rows {
            for c in row.get_columns() {
                if !columns.contains(&c) {
                    columns.push(c);
                }
            }
        }
        columns
    }

    /// setRows(array $rows)
    pub fn set_rows(&mut self, rows: Vec<SQLAssignmentRow>) -> &mut Self {
        self.clear().add_rows(rows)
    }

    /// addRows(array $rows)
    pub fn add_rows(&mut self, rows: Vec<SQLAssignmentRow>) -> &mut Self {
        for row in rows {
            self.add_row(row);
        }
        self
    }

    /// currentRow(true)
    pub fn current_row(&mut self) -> &mut SQLAssignmentRow {
        if self.rows.is_empty() {
            self.rows.push(SQLAssignmentRow::default());
        }
        self.rows.last_mut().unwrap()
    }

    /// clearRow()
    pub fn clear_row(&mut self) -> &mut Self {
        self.current_row().clear();
        self
    }

    /// clear()
    pub fn clear(&mut self) -> &mut Self {
        self.rows.clear();
        self
    }
}

impl SQLWriteExpression for SQLInsert {
    fn add_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String> {
        self.current_row().add_assignments(assignments)?;
        Ok(self)
    }

    fn set_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String> {
        self.current_row().set_assignments(assignments)?;
        Ok(self)
    }

    fn get_assignments(&mut self) -> Vec<(String, Assignment)> {
        self.current_row().get_assignments().clone()
    }

    fn assign(&mut self, field: &str, value: PhpValue) -> Result<&mut Self, String> {
        self.current_row().assign(field, value)?;
        Ok(self)
    }

    fn assign_sql(&mut self, field: &str, sql: &str) -> Result<&mut Self, String> {
        self.current_row().assign_sql(field, sql)?;
        Ok(self)
    }
}

impl SQLExpressionTrait for SQLInsert {
    fn expression(&self) -> &SQLExpression {
        &self.expression
    }

    fn expression_mut(&mut self) -> &mut SQLExpression {
        &mut self.expression
    }

    /// isEmpty()
    fn is_empty(&self) -> bool {
        self.into.as_deref().is_none_or(|i| i.is_empty() || i == "0") || self.rows.is_empty()
    }

    fn query_ref(&self) -> SQLQueryRef<'_> {
        SQLQueryRef::Insert(self)
    }
}
