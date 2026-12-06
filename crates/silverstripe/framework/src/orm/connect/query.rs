//! `SilverStripe\ORM\Connect\Query` – the result of a database query: its records (each a column name →
//! value map in column order) and the helpers column(), keyedColumn(), map(), record(), value() and
//! table().
//!
//! getIterator() is a generator over the result's cursor in PHP: it fetches the rows one by one and
//! rewinds the cursor only when it has run through all of them. record() takes the current row of a
//! fresh generator, so it advances the cursor without rewinding it (a later iteration starts at the next
//! row), as in PHP. Here the cursor is fetch() and rewind().

use crate::core::convert;
use crate::php_serialize::{php_key, Key, PhpValue};

/// a record: `[$column => $value]`
pub type Record = Vec<(String, PhpValue)>;

/// `SilverStripe\ORM\Connect\Query`: a query result; the abstract methods are the required ones.
pub trait Query {
    /// the next row of the result's cursor (the body of the generator's loop); Err for PHP's exceptions
    fn fetch(&mut self) -> Result<Option<Record>, String>;

    /// rewind(): the cursor back to the first row
    fn rewind(&mut self);

    /// numRecords()
    fn num_records(&self) -> Option<i64>;

    /// getIterator(): all the rows from the cursor on, then the cursor is rewound
    fn get_iterator(&mut self) -> Result<Vec<Record>, String> {
        let mut records = vec![];
        while let Some(r) = self.fetch()? {
            records.push(r);
        }
        // Reset so the query can be iterated over again
        self.rewind();
        Ok(records)
    }

    /// column($column): the values of the column (the first one when none is given; a missing column
    /// is null, with PHP's "Undefined array key" warning)
    fn column(&mut self, column: Option<&str>) -> Result<Vec<PhpValue>, String> {
        let column = column.filter(|c| !c.is_empty() && *c != "0");
        Ok(self
            .get_iterator()?
            .into_iter()
            .map(|record| match column {
                Some(c) => record.into_iter().find(|(k, _)| k == c).map(|(_, v)| v).unwrap_or(PhpValue::Null),
                None => record.into_iter().next().map(|(_, v)| v).unwrap_or(PhpValue::Null),
            })
            .collect())
    }

    /// keyedColumn(): the values of the first column keyed by themselves (`$column[$val] = $val`)
    fn keyed_column(&mut self) -> Result<PhpValue, String> {
        let mut column = PhpValue::Array(vec![]);
        for record in self.get_iterator()? {
            let val = record.into_iter().next().map(|(_, v)| v).unwrap_or(PhpValue::Null);
            array_set(&mut column, array_key(&val), val);
        }
        Ok(column)
    }

    /// map(): the second column keyed by the first (false when there is no second column)
    fn map(&mut self) -> Result<PhpValue, String> {
        let mut column = PhpValue::Array(vec![]);
        for record in self.get_iterator()? {
            let mut values = record.into_iter().map(|(_, v)| v);
            let key = values.next().unwrap_or(PhpValue::Bool(false));
            let val = values.next().unwrap_or(PhpValue::Bool(false));
            array_set(&mut column, array_key(&key), val);
        }
        Ok(column)
    }

    /// record(): the current row of a fresh iterator (the cursor is not rewound unless there is none)
    fn record(&mut self) -> Result<Option<Record>, String> {
        match self.fetch()? {
            Some(r) => Ok(Some(r)),
            None => {
                self.rewind();
                Ok(None)
            }
        }
    }

    /// value(): the first value of record()
    fn value(&mut self) -> Result<Option<PhpValue>, String> {
        Ok(self.record()?.and_then(|r| r.into_iter().next().map(|(_, v)| v)))
    }

    /// table(): the records as an HTML table ("No records found" without any)
    fn table(&mut self) -> Result<String, String> {
        let mut first = true;
        let mut result = "<table>\n".to_string();
        for record in self.get_iterator()? {
            if first {
                result.push_str("<tr>");
                for (k, _) in &record {
                    result.push_str(&format!("<th>{}</th> ", convert::raw2xml(k)));
                }
                result.push_str("</tr> \n");
            }
            result.push_str("<tr>");
            for (_, v) in &record {
                result.push_str(&format!("<td>{}</td> ", convert::raw2xml(&v.to_php_string())));
            }
            result.push_str("</tr> \n");
            first = false;
        }
        result.push_str("</table>\n");
        if first {
            return Ok("No records found".into());
        }
        Ok(result)
    }
}

/// a value as an array key: null "", bool and float as int, an integer string as int
fn array_key(v: &PhpValue) -> Key {
    match v {
        PhpValue::Null => Key::Str(String::new()),
        PhpValue::Bool(b) => Key::Int(*b as i64),
        PhpValue::Int(i) => Key::Int(*i),
        PhpValue::Float(f) => Key::Int(*f as i64),
        other => php_key(&other.to_php_string()),
    }
}

/// `$array[$key] = $value` (in place when the key exists)
fn array_set(array: &mut PhpValue, key: Key, value: PhpValue) {
    if let PhpValue::Array(a) = array {
        match a.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = value,
            None => a.push((key, value)),
        }
    }
}

/// `$data[$name] = $value` of a row: a repeated column name keeps its first position and takes the
/// last value
pub(crate) fn record_set(record: &mut Record, name: &str, value: PhpValue) {
    match record.iter_mut().find(|(k, _)| k == name) {
        Some(e) => e.1 = value,
        None => record.push((name.to_string(), value)),
    }
}

/// `(float)$value`
pub(crate) fn to_float(v: &PhpValue) -> f64 {
    match v {
        PhpValue::Null => 0.0,
        PhpValue::Bool(b) => *b as i64 as f64,
        PhpValue::Int(i) => *i as f64,
        PhpValue::Float(f) => *f,
        other => crate::php_ops::float_cast_str(&other.to_php_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a result of rows with a cursor
    struct Rows(Vec<Record>, usize);

    impl Query for Rows {
        fn fetch(&mut self) -> Result<Option<Record>, String> {
            let r = self.0.get(self.1).cloned();
            if r.is_some() {
                self.1 += 1;
            }
            Ok(r)
        }
        fn rewind(&mut self) {
            self.1 = 0;
        }
        fn num_records(&self) -> Option<i64> {
            Some(self.0.len() as i64)
        }
    }

    fn rows() -> Rows {
        let r = |a: &str, b: PhpValue| vec![("ID".to_string(), PhpValue::str(a)), ("Title".to_string(), b)];
        Rows(vec![r("1", PhpValue::str("A & B")), r("2", PhpValue::Null), r("1", PhpValue::Float(1.5))], 0)
    }

    #[test]
    fn helpers() {
        let mut q = rows();
        assert_eq!(q.column(None).unwrap(), vec![PhpValue::str("1"), PhpValue::str("2"), PhpValue::str("1")]);
        assert_eq!(q.column(Some("Title")).unwrap()[1], PhpValue::Null);
        assert_eq!(q.column(Some("Nope")).unwrap(), vec![PhpValue::Null; 3]);
        assert_eq!(q.keyed_column().unwrap(), PhpValue::Array(vec![(Key::Int(1), PhpValue::str("1")), (Key::Int(2), PhpValue::str("2"))]));
        assert_eq!(q.map().unwrap(), PhpValue::Array(vec![(Key::Int(1), PhpValue::Float(1.5)), (Key::Int(2), PhpValue::Null)]));
        assert_eq!(
            q.table().unwrap(),
            "<table>\n<tr><th>ID</th> <th>Title</th> </tr> \n<tr><td>1</td> <td>A &amp; B</td> </tr> \n<tr><td>2</td> <td></td> </tr> \n<tr><td>1</td> <td>1.5</td> </tr> \n</table>\n"
        );
        // record() leaves the cursor after the first row
        assert_eq!(q.value().unwrap(), Some(PhpValue::str("1")));
        assert_eq!(q.value().unwrap(), Some(PhpValue::str("2")));
        assert_eq!(q.column(None).unwrap(), vec![PhpValue::str("1")]);
        assert_eq!(Rows(vec![], 0).table().unwrap(), "No records found");
        assert_eq!(Rows(vec![], 0).record().unwrap(), None);
    }
}
