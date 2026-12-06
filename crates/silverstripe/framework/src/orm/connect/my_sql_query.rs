//! `SilverStripe\ORM\Connect\MySQLQuery` – the result of a plain (text protocol) mysqli query: every
//! value a string or null, the FLOAT, DOUBLE and DECIMAL columns cast to float. A query without a
//! result set (an INSERT, UPDATE …: mysqli's `true`) has no rows and no number of rows.

use super::database_exception::DATABASE_EXCEPTION;
use super::query::{record_set, to_float, Query, Record};
use crate::php_serialize::PhpValue;

/// MYSQLI_TYPE_DECIMAL, MYSQLI_TYPE_FLOAT, MYSQLI_TYPE_DOUBLE, MYSQLI_TYPE_NEWDECIMAL
pub const FLOAT_TYPES: [u8; 4] = [0, 4, 5, 246];
/// TINY, SHORT, LONG, LONGLONG, INT24, YEAR: native ints (MYSQLI_OPT_INT_AND_FLOAT_NATIVE of the
/// connector; an unsigned value beyond the int range stays a string)
pub const INT_TYPES: [u8; 6] = [1, 2, 3, 8, 9, 13];

/// a field of mysqli_result::fetch_fields(): its name and MYSQLI_TYPE_*
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// The column name.
    pub name: String,
    /// The column type (MYSQLI_TYPE_*).
    pub type_: u8,
}

/// the mysqli_result: the fields, the buffered rows (NULL or the text of the value) and the cursor
#[derive(Clone, Debug, Default)]
pub struct ResultHandle {
    /// The fields of the result set.
    pub fields: Vec<Field>,
    /// The buffered rows: per column NULL or the text of the value.
    pub rows: Vec<Vec<Option<String>>>,
    /// The cursor: the index of the next row.
    pub pos: usize,
}

impl ResultHandle {
    /// a result set of the mysql crate (text protocol): the columns and rows
    pub fn from_mysql(columns: &[mysql::Column], rows: Vec<mysql::Row>) -> ResultHandle {
        let fields = columns.iter().map(|c| Field { name: c.name_str().into_owned(), type_: c.column_type() as u8 }).collect();
        let rows = rows
            .into_iter()
            .map(|r| {
                r.unwrap()
                    .into_iter()
                    .map(|v| match v {
                        mysql::Value::NULL => None,
                        mysql::Value::Bytes(b) => Some(String::from_utf8_lossy(&b).into_owned()),
                        other => Some(other.as_sql(true).trim_matches('\'').to_string()),
                    })
                    .collect()
            })
            .collect();
        ResultHandle { fields, rows, pos: 0 }
    }
}

/// `SilverStripe\ORM\Connect\MySQLQuery`: the result of a plain mysqli query.
pub struct MySQLQuery {
    handle: Option<ResultHandle>,
    columns: Vec<Field>,
}

impl MySQLQuery {
    /// new MySQLQuery($database, $handle): the fields of a result set
    pub fn new(handle: Option<ResultHandle>) -> MySQLQuery {
        let columns = handle.as_ref().map(|h| h.fields.clone()).unwrap_or_default();
        MySQLQuery { handle, columns }
    }
}

impl Query for MySQLQuery {
    /// fetch_array(MYSQLI_NUM): the values by their field's name, the float types as float
    fn fetch(&mut self) -> Result<Option<Record>, String> {
        let Some(handle) = &mut self.handle else { return Ok(None) };
        let Some(row) = handle.rows.get(handle.pos).cloned() else { return Ok(None) };
        handle.pos += 1;
        let mut data = vec![];
        for (i, value) in row.into_iter().enumerate() {
            let Some(column) = self.columns.get(i) else {
                return Err(format!("{DATABASE_EXCEPTION}: Can't get metadata for column {i}"));
            };
            let mut value = value.map(PhpValue::Str).unwrap_or(PhpValue::Null);
            if FLOAT_TYPES.contains(&column.type_) {
                value = PhpValue::Float(to_float(&value));
            } else if INT_TYPES.contains(&column.type_) {
                if let PhpValue::Str(s) = &value {
                    if let Ok(i) = s.parse::<i64>() {
                        value = PhpValue::Int(i);
                    }
                }
            }
            record_set(&mut data, &column.name, value);
        }
        Ok(Some(data))
    }

    /// rewind(): data_seek(0)
    fn rewind(&mut self) {
        if let Some(h) = &mut self.handle {
            h.pos = 0;
        }
    }

    /// numRecords(): num_rows, null without a result set
    fn num_records(&self) -> Option<i64> {
        self.handle.as_ref().map(|h| h.rows.len() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows() {
        let handle = ResultHandle {
            fields: vec![Field { name: "ID".into(), type_: 3 }, Field { name: "Price".into(), type_: 246 }, Field { name: "ID".into(), type_: 253 }],
            rows: vec![vec![Some("1".into()), Some("2.50".into()), Some("x".into())], vec![Some("2".into()), None, None]],
            pos: 0,
        };
        let mut q = MySQLQuery::new(Some(handle));
        assert_eq!(q.num_records(), Some(2));
        let rows = q.get_iterator().unwrap();
        assert_eq!(rows[0], vec![("ID".to_string(), PhpValue::str("x")), ("Price".to_string(), PhpValue::Float(2.5))]);
        assert_eq!(rows[1], vec![("ID".to_string(), PhpValue::Null), ("Price".to_string(), PhpValue::Float(0.0))]);
        assert_eq!(q.get_iterator().unwrap().len(), 2);
        let mut none = MySQLQuery::new(None);
        assert_eq!(none.num_records(), None);
        assert!(none.get_iterator().unwrap().is_empty());
        let mut short = MySQLQuery::new(Some(ResultHandle { fields: vec![], rows: vec![vec![Some("1".into())]], pos: 0 }));
        assert_eq!(short.get_iterator().unwrap_err(), "SilverStripe\\ORM\\Connect\\DatabaseException: Can't get metadata for column 0");
    }
}
