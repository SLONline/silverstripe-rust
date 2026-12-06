//! `SilverStripe\ORM\Connect\MySQLStatement` – the result of a prepared mysqli statement, bound and
//! buffered: the values with mysqlnd's native types (integers as int, DATE/DECIMAL … as string), the
//! FLOAT, DOUBLE and DECIMAL columns cast to float. The values are bound by column name, so a repeated
//! name is one column (its first position, the value of the last one).

use super::my_sql_query::{Field, FLOAT_TYPES};
use super::query::{record_set, to_float, Query, Record};
use crate::php_serialize::PhpValue;

/// the buffered statement: the metadata fields, the rows and the cursor
#[derive(Clone, Debug, Default)]
pub struct StatementHandle {
    /// The metadata fields of the result.
    pub fields: Vec<Field>,
    /// The buffered rows, with native types.
    pub rows: Vec<Vec<PhpValue>>,
    /// The cursor: the index of the next row.
    pub pos: usize,
}

/// `SilverStripe\ORM\Connect\MySQLStatement`: the result of a prepared mysqli statement.
pub struct MySQLStatement {
    statement: StatementHandle,
    bound: bool,
    columns: Vec<String>,
    /// `$types[$name]`
    types: Vec<(String, u8)>,
}

impl MySQLStatement {
    /// new MySQLStatement($statement, $metadata): bound and buffered at once
    pub fn new(statement: StatementHandle) -> MySQLStatement {
        let mut s = MySQLStatement { statement, bound: false, columns: vec![], types: vec![] };
        s.bind();
        s
    }

    /// bind(): the columns and their types by name
    fn bind(&mut self) {
        for field in &self.statement.fields {
            self.columns.push(field.name.clone());
            match self.types.iter_mut().find(|(n, _)| *n == field.name) {
                Some(t) => t.1 = field.type_,
                None => self.types.push((field.name.clone(), field.type_)),
            }
        }
        self.bound = true;
    }

    /// the columns of the result
    pub fn columns(&self) -> &[String] {
        &self.columns
    }
}

impl Query for MySQLStatement {
    /// fetch(): the bound values of the next row
    fn fetch(&mut self) -> Result<Option<Record>, String> {
        let Some(values) = self.statement.rows.get(self.statement.pos).cloned() else { return Ok(None) };
        self.statement.pos += 1;
        // $boundValues: by name, in the order of the first binding
        let mut bound: Record = vec![];
        for (field, value) in self.statement.fields.iter().zip(values) {
            record_set(&mut bound, &field.name, value);
        }
        let mut row = vec![];
        for (key, mut value) in bound {
            let type_ = self.types.iter().find(|(n, _)| *n == key).map(|t| t.1).unwrap_or(0xff);
            if FLOAT_TYPES.contains(&type_) {
                value = PhpValue::Float(to_float(&value));
            }
            row.push((key, value));
        }
        Ok(Some(row))
    }

    /// rewind(): data_seek(0)
    fn rewind(&mut self) {
        self.statement.pos = 0;
    }

    /// numRecords(): num_rows()
    fn num_records(&self) -> Option<i64> {
        Some(self.statement.rows.len() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows() {
        let s = StatementHandle {
            fields: vec![Field { name: "ID".into(), type_: 3 }, Field { name: "Amount".into(), type_: 246 }, Field { name: "ID".into(), type_: 253 }],
            rows: vec![vec![PhpValue::Int(1), PhpValue::str("10.20"), PhpValue::str("x")], vec![PhpValue::Int(2), PhpValue::Null, PhpValue::Null]],
            pos: 0,
        };
        let mut q = MySQLStatement::new(s);
        assert_eq!(q.num_records(), Some(2));
        assert_eq!(q.columns(), ["ID", "Amount", "ID"]);
        let rows = q.get_iterator().unwrap();
        assert_eq!(rows[0], vec![("ID".to_string(), PhpValue::str("x")), ("Amount".to_string(), PhpValue::Float(10.2))]);
        assert_eq!(rows[1], vec![("ID".to_string(), PhpValue::Null), ("Amount".to_string(), PhpValue::Float(0.0))]);
        assert_eq!(q.value().unwrap(), Some(PhpValue::str("x")));
    }
}
