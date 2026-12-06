//! SilverStripe\ORM\Queries\SQLWriteExpression: the assignment methods of SQLInsert and SQLUpdate

use super::sql_assignment_row::Assignment;
use crate::php_serialize::PhpValue;

/// `SilverStripe\ORM\Queries\SQLWriteExpression`: the assignments of a write query.
pub trait SQLWriteExpression {
    /// addAssignments(array $assignments)
    fn add_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String>;
    /// setAssignments(array $assignments)
    fn set_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String>;
    /// getAssignments()
    fn get_assignments(&mut self) -> Vec<(String, Assignment)>;
    /// assign($field, $value)
    fn assign(&mut self, field: &str, value: PhpValue) -> Result<&mut Self, String>;
    /// assignSQL($field, $sql)
    fn assign_sql(&mut self, field: &str, sql: &str) -> Result<&mut Self, String>;
}
