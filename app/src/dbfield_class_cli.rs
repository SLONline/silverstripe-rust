//! `ss-rust dbfield-class <cases>` – the DBField classes of ORM\FieldType (one struct per class) method by
//! method, for tools/dbfield-class/compare.sh.

use framework::forms::nullable_field::NullableField;
use framework::orm::field_type::db_field::{create_object, spec_arg, DBFieldTrait, DBIndexable};
use framework::php_serialize::{Key, PhpValue};
use framework::i18n::i18n::I18n;
use framework::view::i18n::Translator;
use framework::view::Engine;

use framework::orm::connect::db_schema_manager::{DBSchemaManager, IndexSpec, Parts, Rows, SchemaState, TableChanges};
use framework::orm::connect::my_sql_schema_manager::MySQLSchemaManager;
use framework::orm::field_type::db_composite::DBCompositeTrait;
use framework::orm::field_type::db_polymorphic_foreign_key::{DBPolymorphicForeignKey, DBPolymorphicForeignKeyTrait, DB_POLYMORPHIC_FOREIGN_KEY};
use framework::orm::DataStore;

/// getValue() of a DBPolymorphicForeignKey: the record (`Object(class)`) read through the database
fn polymorphic_record(f: &dyn DBFieldTrait, ds: &DataStore) -> Option<PhpValue> {
    let mut key = DBPolymorphicForeignKey::new(Some("F"), vec![]);
    let id = f.call("getidvalue", &[])?;
    let class = f.call("getclassvalue", &[])?;
    key.set_field("ID", id, false).ok()?;
    key.set_field("Class", class, false).ok()?;
    key.get_value_in(ds).ok().flatten().map(|r| PhpValue::Object(r.class().to_string(), String::new()))
}

/// a call's result as the PHP harness prints it (an object is `OBJECT`)
fn printed(v: PhpValue) -> PhpValue {
    match v {
        PhpValue::Object(..) => PhpValue::str("OBJECT"),
        v => v,
    }
}

/// A schema manager without a database (getFieldSpec() of the classes that ask the schema)
#[derive(Default)]
struct NoDb(SchemaState);

impl DBSchemaManager for NoDb {
    fn state(&mut self) -> &mut SchemaState {
        &mut self.0
    }
    fn query(&mut self, _sql: &str) -> Rows {
        vec![]
    }
    fn prepared_query(&mut self, _sql: &str, _params: &[PhpValue]) -> u64 {
        0
    }
    fn quote_string(&self, s: &str) -> String {
        format!("'{s}'")
    }
    fn table_list(&mut self) -> Vec<(String, String)> {
        vec![]
    }
    fn has_table(&mut self, _table: &str) -> bool {
        false
    }
    fn field_list(&mut self, _table: &str) -> Vec<(String, String)> {
        vec![]
    }
    fn index_list(&mut self, _table: &str) -> Vec<(String, IndexSpec)> {
        vec![]
    }
    fn index_key(&self, _table: &str, index: &str) -> String {
        index.into()
    }
    fn create_table(&mut self, _: &str, _: &[(String, String)], _: &[(String, IndexSpec)], _: Option<&str>) {}
    fn create_field(&mut self, _: &str, _: &str, _: &str) {}
    fn alter_field(&mut self, _: &str, _: &str, _: &str) {}
    fn create_index(&mut self, _: &str, _: &str, _: &IndexSpec) {}
    fn alter_index(&mut self, _: &str, _: &str, _: &IndexSpec) {}
    fn db_data_type(&self, _: &str) -> String {
        String::new()
    }
    fn alter_table(&mut self, _: &str, _: &TableChanges) {}
    fn rename_table(&mut self, _: &str, _: &str) {}
    fn rename_field(&mut self, _: &str, _: &str, _: &str) {}
    fn check_and_repair_table(&mut self, _: &str) -> bool {
        true
    }
    fn id_column(&mut self, _as_db_value: bool, _has_auto_inc_pk: bool) -> String {
        "int(11) not null auto_increment".into()
    }
    fn type_spec(&mut self, ty: &str, _parts: &Parts) -> String {
        ty.into()
    }
    fn table_engine(&mut self, _table: &str) -> String {
        String::new()
    }
}

/// the value, or the panic of a PHP error as `EXCEPTION <message>`
fn caught(f: impl FnOnce() -> PhpValue) -> PhpValue {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|e| {
        let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        PhpValue::Str(format!("EXCEPTION {msg}"))
    })
}

fn res(r: Result<PhpValue, String>) -> PhpValue {
    r.unwrap_or_else(|e| PhpValue::Str(format!("EXCEPTION {e}")))
}

fn spec_norm(f: &dyn DBFieldTrait, ds: Option<&DataStore>) -> PhpValue {
    use framework::orm::connect::db_schema_manager::FieldSpec;
    let mut no_db = NoDb::default();
    let mut my_sql;
    // the schema manager of the database, as in PHP (IdColumn() asks the server version)
    let sm: &mut dyn DBSchemaManager = match ds {
        Some(ds) => {
            my_sql = MySQLSchemaManager::new(ds);
            &mut my_sql
        }
        None => &mut no_db,
    };
    match f.get_field_spec(sm) {
        None => PhpValue::str("NO METHOD"),
        Some(FieldSpec::Str(s)) => PhpValue::Str(s),
        Some(FieldSpec::Arr { ty, parts, generated }) => {
            let k = |s: &str| Key::Str(s.into());
            // only the enum / set specs have an `enums` part
            let has_enums = ty == "enum" || ty == "set";
            let mut a = vec![
                (k("type"), PhpValue::Str(ty)),
                (k("datatype"), if parts.datatype.is_empty() { PhpValue::Null } else { PhpValue::Str(parts.datatype) }),
                (k("precision"), parts.precision.map(PhpValue::Str).unwrap_or(PhpValue::Null)),
                (k("default"), parts.default.unwrap_or(PhpValue::Null)),
                (k("enums"), if parts.enums.is_empty() && !has_enums { PhpValue::Null } else { PhpValue::list(parts.enums.into_iter().map(PhpValue::Str).collect()) }),
            ];
            if let Some((e, t)) = generated {
                a.push((k("generated"), PhpValue::Array(vec![(k("expression"), PhpValue::Str(e)), (k("type"), PhpValue::Str(t))])));
            }
            PhpValue::Array(a)
        }
    }
}

pub fn run(e: &Engine, ds: Option<&DataStore>, cases: &str) -> String {
    let mut out = String::new();
    let t = Translator::default();
    if std::env::var("SS_DEBUG_PANIC").is_err() { std::panic::set_hook(Box::new(|_| {})); }
    for line in cases.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        let (spec, json) = (parts[0], parts[1]);
        let calls: Vec<serde_json::Value> = parts.get(2).map(|c| serde_json::from_str(c).unwrap()).unwrap_or_default();
        // the optional 4th column: the current locale of the case
        I18n::set_locale(parts.get(3).copied().unwrap_or("en_US"));
        out.push_str(&format!("=== {line}\n"));
        let value = spec_arg(&serde_json::from_str(json).unwrap());
        let mut f = match create_object(spec, Some("F")).and_then(|mut f| f.try_set_value(value, None, false).map(|_| f)) {
            Ok(f) => f,
            Err(err) => {
                out.push_str(&PhpValue::list(vec![PhpValue::list(vec![PhpValue::str("EXCEPTION"), PhpValue::Str(err)])]).json_encode());
                out.push('\n');
                continue;
            }
        };
        let mut items: Vec<(String, PhpValue)> = vec![];
        let call = |f: &dyn DBFieldTrait, m: &str, args: &[PhpValue]| caught(|| f.call(&m.to_lowercase(), args).unwrap_or_else(|| PhpValue::Str(format!("NO CALL {m}"))));
        let ff: &dyn DBFieldTrait = &*f;
        for (k, m) in [("name", "getName"), ("value", "getValue"), ("exists", "exists")] {
            items.push((k.into(), call(ff, m, &[])));
        }
        items.push(("prep".into(), caught(|| ff.prep_value_for_db(&ff.get_value()))));
        items.push(("null".into(), caught(|| ff.null_value())));
        items.push((
            "manip".into(),
            caught(|| {
                let mut fields = vec![];
                ff.write_to_manipulation(&mut fields);
                PhpValue::Array(fields.into_iter().map(|(k, v)| (Key::from_str(&k), v)).collect())
            }),
        ));
        for (k, m) in [("indexType", "getIndexType"), ("indexSpecs", "getIndexSpecs"), ("default", "getDefaultValue"), ("options", "getOptions")] {
            items.push((k.into(), call(ff, m, &[])));
        }
        for m in ["forTemplate", "XML", "ATT", "HTMLATT", "URLATT", "RAWURLATT", "JS", "JSON", "CDATA", "HTML", "RAW", "debug", "getSchemaValue", "scalarValueOnly", "getMinValue", "getMaxValue"] {
            items.push((m.into(), call(ff, m, &[])));
        }
        // DBPolymorphicForeignKey::getValue() is the record: the value and what DBField renders of it
        if let Some(record) = ds.filter(|_| ff.is_a(DB_POLYMORPHIC_FOREIGN_KEY)).and_then(|ds| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| polymorphic_record(ff, ds))).ok().flatten()) {
            let mut as_field = create_object("Varchar", Some("F")).expect("Varchar");
            as_field.set_value(record.clone(), None, false);
            for (k, v) in items.iter_mut() {
                match k.as_str() {
                    "value" | "prep" | "getSchemaValue" => *v = record.clone(),
                    "forTemplate" | "XML" | "ATT" | "HTMLATT" | "URLATT" | "RAWURLATT" | "JS" | "JSON" | "CDATA" | "HTML" | "RAW" => *v = call(&*as_field, k, &[]),
                    _ => {}
                }
            }
        }
        items.push((
            "validate".into(),
            caught(|| res(ff.validate_with(&t).map(|r| PhpValue::list(r.messages.iter().map(|m| PhpValue::str(m.message.clone())).collect())))),
        ));
        let scaffold = match ff.scaffold_form_field(None, e) {
            None => PhpValue::Null,
            Some(s) => {
                let s = s.borrow();
                let mut c = s.class_name().to_string();
                if let Some(n) = s.downcast_ref::<NullableField>() {
                    c = format!("{c}/{}", n.value_field.borrow().class_name());
                }
                PhpValue::Str(c)
            }
        };
        items.push(("scaffold".into(), scaffold));
        items.push(("searchFilter".into(), ff.default_search_filter(None).map(|s| PhpValue::str(s.class())).unwrap_or(PhpValue::Null)));
        items.push(("fieldSpec".into(), caught(|| spec_norm(ff, ds))));
        for c in &calls {
            let a = c.as_array().unwrap();
            let m = a[0].as_str().unwrap();
            let args: Vec<PhpValue> = a[1..].iter().map(spec_arg).collect();
            let v = match m {
                // mutators: the field after the call
                "setIndexType" => res(f.set_index_type(args[0].clone()).map(PhpValue::Str)),
                "scaffoldSearchField" => f.scaffold_search_field(None, e).map(|_| PhpValue::str("OBJECT")).unwrap_or(PhpValue::Null),
                _ => match f.call_mut(&m.to_lowercase(), &args) {
                    Some(r) => printed(res(r)),
                    None => printed(call(&*f, m, &args)),
                },
            };
            items.push((m.into(), v));
        }
        let _ = &mut f;
        let list = PhpValue::list(items.into_iter().map(|(k, v)| PhpValue::list(vec![PhpValue::Str(k), v])).collect());
        out.push_str(&list.json_encode());
        out.push('\n');
    }
    out
}
