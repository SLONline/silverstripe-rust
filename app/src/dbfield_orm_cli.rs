//! `ss-rust dbfield-orm <cases>` – DBField types on the ORM write side (setValue, exists, prepValueForDB, nullValue,
//! writeToManipulation, validate, scaffoldFormField class) for tools/dbfield-orm-compare.sh.

use framework::orm::field_type::db_field::DBField;
use framework::php_serialize::{Key, PhpValue};
use serde_json::Value as Json;

fn to_php(v: &Json) -> PhpValue {
    match v {
        Json::Null => PhpValue::Null,
        Json::Bool(b) => PhpValue::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => PhpValue::Int(i),
            None => PhpValue::Float(n.as_f64().unwrap_or(0.0)),
        },
        Json::String(s) => PhpValue::Str(s.clone()),
        Json::Array(a) => PhpValue::list(a.iter().map(to_php).collect()),
        Json::Object(o) => PhpValue::Array(o.iter().map(|(k, v)| (Key::from_str(k), to_php(v))).collect()),
    }
}

pub fn run(cases: &str) -> String {
    let mut out = String::new();
    for line in cases.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (spec, json) = line.split_once('\t').unwrap();
        out.push_str(&format!("=== {spec} {json}\n"));
        let value = to_php(&serde_json::from_str(json).unwrap());
        let f = match DBField::try_create_field(spec, value, "F") {
            Ok(f) => f,
            Err(e) => {
                out.push_str(&format!("EXCEPTION {e}\n"));
                continue;
            }
        };
        let mut fields = vec![];
        f.write_to_manipulation(&mut fields);
        let result = match f.try_validate() {
            Ok(r) => r,
            Err(e) => {
                out.push_str(&format!("EXCEPTION {e}\n"));
                continue;
            }
        };
        let messages: Vec<PhpValue> = result.messages.iter().map(|m| PhpValue::str(m.message.clone())).collect();
        let res = PhpValue::list(vec![
            f.value.clone(),
            PhpValue::Bool(f.exists()),
            f.prep_value_for_db(&f.value),
            f.null_value(),
            PhpValue::Array(fields.into_iter().map(|(k, v)| (Key::Str(k), v)).collect()),
            PhpValue::list(messages),
            f.scaffold_form_field_class().map(PhpValue::str).unwrap_or(PhpValue::Null),
        ]);
        out.push_str(&res.json_encode());
        out.push('\n');
    }
    out
}
