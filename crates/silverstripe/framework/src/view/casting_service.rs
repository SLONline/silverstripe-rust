//! `SilverStripe\View\CastingService` – turns a raw value into the object templates use: the field's
//! explicit casting (`castingHelper()`), an ArrayList / ArrayData for arrays, otherwise the source's
//! `default_cast` or a DBField by the PHP type (DBBoolean, DBText, DBFloat, DBInt).

use crate::orm::field_type::db_field::DBField;
use crate::php_serialize::{Key, PhpValue};

/// The cast result
pub enum Cast {
    /// an object is used as it is
    Object(PhpValue),
    /// a `DBField` made by casting
    Field(DBField),
    /// `ArrayList::create($data)` of a list
    ArrayList(Vec<PhpValue>),
    /// `ArrayData::create($data)` of a map
    ArrayData(Vec<(Key, PhpValue)>),
}

/// What cast() reads from the source ModelData: `castingHelper($fieldName)` and the `default_cast`
/// of the source or its failovers (first not null)
#[derive(Clone, Debug, Default)]
pub struct CastingSource<'a> {
    /// `castingHelper($fieldName)` of the source
    pub casting_helper: Option<&'a str>,
    /// the `default_cast` of the source and of its failovers, in order
    pub default_casts: Vec<Option<&'a str>>,
}

/// `array_is_list()`
fn is_list(a: &[(Key, PhpValue)]) -> bool {
    a.iter().enumerate().all(|(i, (k, _))| *k == Key::Int(i as i64))
}

/// `SilverStripe\View\CastingService`: casts raw values to the objects templates use.
pub struct CastingService;

impl CastingService {
    /// cast($data, $source, $fieldName, $strict): None for null unless strict
    pub fn cast(data: &PhpValue, source: Option<&CastingSource>, field_name: &str, strict: bool) -> Option<Cast> {
        if let PhpValue::Object(..) = data {
            return Some(Cast::Object(data.clone()));
        }
        if !strict && data.is_null() {
            return None;
        }
        // Cast to object if there's an explicit casting for this field
        if let Some(key) = source.and_then(|s| s.casting_helper).filter(|k| !k.is_empty()) {
            let mut f = DBField::create_field(key, PhpValue::Null, field_name);
            f.set_value(data.clone());
            return Some(Cast::Field(f));
        }
        // Wrap arrays in ModelData so templates can handle them
        if let PhpValue::Array(a) = data {
            return Some(if is_list(a) { Cast::ArrayList(a.iter().map(|(_, v)| v.clone()).collect()) } else { Cast::ArrayData(a.clone()) });
        }
        let key = Self::get_default_service_key(data, source);
        let mut f = DBField::create_field(&key, PhpValue::Null, field_name);
        f.set_value(data.clone());
        Some(Cast::Field(f))
    }

    /// getDefaultServiceKey(): the source's default_cast (or its failover's), else by gettype()
    pub fn get_default_service_key(data: &PhpValue, source: Option<&CastingSource>) -> String {
        if let Some(d) = source.and_then(|s| s.default_casts.iter().flatten().next()) {
            return d.to_string();
        }
        match data {
            PhpValue::Bool(_) => "Boolean",
            PhpValue::Float(_) => "Float",
            PhpValue::Int(_) => "Int",
            _ => "Text",
        }
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orm::field_type::db_field::FieldClass;

    fn kind(c: Option<Cast>) -> String {
        match c {
            Some(Cast::Field(f)) => match f.class {
                FieldClass::Boolean => "DBBoolean",
                FieldClass::Int => "DBInt",
                FieldClass::Float => "DBFloat",
                FieldClass::Text => "DBText",
                FieldClass::HTMLText => "DBHTMLText",
                FieldClass::Varchar(_) => "DBVarchar",
                _ => "other",
            }
            .into(),
            Some(Cast::ArrayList(_)) => "ArrayList".into(),
            Some(Cast::ArrayData(_)) => "ArrayData".into(),
            Some(Cast::Object(_)) => "object".into(),
            None => "null".into(),
        }
    }

    #[test]
    fn casts_as_php() {
        let c = |v: PhpValue| kind(CastingService::cast(&v, None, "F", false));
        assert_eq!(c(PhpValue::Bool(true)), "DBBoolean");
        assert_eq!(c(PhpValue::Int(1)), "DBInt");
        assert_eq!(c(PhpValue::Float(1.5)), "DBFloat");
        assert_eq!(c(PhpValue::str("x")), "DBText");
        assert_eq!(c(PhpValue::Null), "null");
        assert_eq!(kind(CastingService::cast(&PhpValue::Null, None, "F", true)), "DBText");
        assert_eq!(c(PhpValue::list(vec![PhpValue::Int(1)])), "ArrayList");
        assert_eq!(c(PhpValue::Array(vec![(Key::Str("a".into()), PhpValue::Int(1))])), "ArrayData");
        let src = CastingSource { casting_helper: Some("HTMLText"), default_casts: vec![] };
        assert_eq!(kind(CastingService::cast(&PhpValue::str("<b>"), Some(&src), "F", false)), "DBHTMLText");
        let src = CastingSource { casting_helper: None, default_casts: vec![None, Some("Varchar")] };
        assert_eq!(kind(CastingService::cast(&PhpValue::Int(1), Some(&src), "F", false)), "DBVarchar");
    }
}
