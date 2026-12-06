//! SilverStripe\ORM\Queries\SQLAssignmentRow: one row of `column => [sql => parameters]`

use crate::php_serialize::{Key, PhpValue};

/// `[$sql => $parameters]`
pub type Assignment = (String, Vec<PhpValue>);

/// `SilverStripe\ORM\Queries\SQLAssignmentRow`: column => `[sql => parameters]`, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SQLAssignmentRow {
    assignments: Vec<(String, Assignment)>,
}

impl SQLAssignmentRow {
    /// __construct(array $values = [])
    pub fn new(values: Vec<(String, PhpValue)>) -> Result<Self, String> {
        let mut r = SQLAssignmentRow::default();
        r.set_assignments(values)?;
        Ok(r)
    }

    /// parseAssignment($value): a plain value becomes `['?' => [$value]]`
    fn parse_assignment(value: PhpValue) -> Result<Assignment, String> {
        let items = match &value {
            PhpValue::Array(items) if value.get("type").is_none() => items.clone(),
            _ => return Ok(("?".into(), vec![value])),
        };
        if items.len() == 1 {
            if let (Key::Str(sql), parameters) = &items[0] {
                let parameters = match parameters {
                    PhpValue::Array(p) => p.iter().map(|(_, v)| v.clone()).collect(),
                    p => vec![p.clone()],
                };
                return Ok((sql.clone(), parameters));
            }
        }
        Err("Nested field assignments should be given as a single parameterised item array in ['?' => ['value']] format)".into())
    }

    /// addAssignments(array $assignments)
    pub fn add_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String> {
        let mut normalised = vec![];
        for (field, value) in assignments {
            normalised.push((field, Self::parse_assignment(value)?));
        }
        for (field, a) in normalised {
            if let Some(slot) = self.assignments.iter_mut().find(|(f, _)| *f == field) {
                slot.1 = a;
            } else {
                self.assignments.push((field, a));
            }
        }
        Ok(self)
    }

    /// setAssignments(array $assignments)
    pub fn set_assignments(&mut self, assignments: Vec<(String, PhpValue)>) -> Result<&mut Self, String> {
        self.clear().add_assignments(assignments)
    }

    /// getAssignments()
    pub fn get_assignments(&self) -> &Vec<(String, Assignment)> {
        &self.assignments
    }

    /// assign($field, $value)
    pub fn assign(&mut self, field: &str, value: PhpValue) -> Result<&mut Self, String> {
        self.add_assignments(vec![(field.into(), value)])
    }

    /// assignSQL($field, $sql)
    pub fn assign_sql(&mut self, field: &str, sql: &str) -> Result<&mut Self, String> {
        self.assign(field, PhpValue::Array(vec![(Key::Str(sql.into()), PhpValue::Array(vec![]))]))
    }

    /// isEmpty()
    pub fn is_empty(&self) -> bool {
        self.assignments.is_empty()
    }

    /// getColumns()
    pub fn get_columns(&self) -> Vec<String> {
        self.assignments.iter().map(|(f, _)| f.clone()).collect()
    }

    /// clear()
    pub fn clear(&mut self) -> &mut Self {
        self.assignments.clear();
        self
    }
}
