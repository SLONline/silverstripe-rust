//! A DataObject / DataList as a template scope: what `ViewLayerData` finds through `ModelData::obj()` on
//! a record of any class (database fields cast by their DBField spec, has_one components, has_many /
//! many_many lists, `getTitle()`, `exists()`) and the SS_List template API of a DataList (Count, First,
//! Last, Sort, Filter, Exclude, Limit, Reverse, Find, byID, Column, …) run as SQL.
//!
//! The lookups read the database through the current DataStore (`DataStore::enter()`); without one a
//! lookup that needs the database finds nothing.

use std::rc::Rc;

use chrono::NaiveDateTime;

use crate::orm::data_list::DataList;
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::field_type::db_field::{DBField, FieldClass};
use crate::orm::has_many_list::HasManyList;
use crate::orm::many_many_list::ManyManyList;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::view::field_type::*;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// a record in a template
#[derive(Clone, Debug)]
pub struct DataObjectView(pub DataObject);

/// a DataList in a template
#[derive(Clone, Debug)]
pub struct DataListView(pub DataList);

impl DataObjectView {
    /// Wrap a record as a template `Value`.
    pub fn value(obj: DataObject) -> Value {
        Value::Obj(Rc::new(DataObjectView(obj)))
    }
}

impl DataListView {
    /// Wrap a list as a template `Value`.
    pub fn value(list: DataList) -> Value {
        Value::Obj(Rc::new(DataListView(list)))
    }
}

/// the DBField object of a value with its spec (DataObject::dbObject() / castingHelper()), as a template value
pub fn db_value(field: &DBField) -> Value {
    let raw = match &field.value {
        PhpValue::Null => None,
        v => Some(v.to_php_string()),
    };
    let int_arg = |i: usize| field.args.split(',').nth(i).and_then(|a| a.trim().parse::<i32>().ok());
    match &field.class {
        FieldClass::PrimaryKey | FieldClass::ForeignKey | FieldClass::Int | FieldClass::BigInt | FieldClass::Year => match &field.value {
            PhpValue::Null => Value::Null,
            v => Value::Int(v.to_int()),
        },
        FieldClass::Boolean => DBBoolean::from_str(raw.as_deref().unwrap_or("")).value(),
        FieldClass::Decimal => DBDecimal::from_str(raw.as_deref(), int_arg(0).unwrap_or(9), int_arg(1).unwrap_or(2)).value(),
        FieldClass::Currency => DBCurrency::from_str(raw.as_deref()).value(),
        FieldClass::Percentage => DBPercentage::from_str(raw.as_deref(), int_arg(0).unwrap_or(4)).value(),
        FieldClass::Float => DBFloat::from_str(raw.as_deref()).value(),
        FieldClass::Double => DBDouble::from_str(raw.as_deref()).value(),
        FieldClass::Varchar(_) | FieldClass::Email | FieldClass::Url | FieldClass::Ip => Value::opt_varchar(&raw),
        FieldClass::ClassName => DBClassName::new(raw.as_deref(), false).value(),
        FieldClass::Locale => DBLocale::new(raw.as_deref()).value(),
        FieldClass::HTMLText => raw.map(Value::html).unwrap_or(Value::Null),
        FieldClass::HTMLVarchar(_) => DBHTMLVarchar::new(raw.as_deref()).value(),
        FieldClass::Enum(_) | FieldClass::MultiEnum(_) => DBEnum::new(raw.as_deref()).value(),
        FieldClass::Datetime => raw
            .and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S").ok())
            .map(Value::Datetime)
            .unwrap_or(Value::Null),
        FieldClass::Date => raw.and_then(|s| chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()).map(Value::Date).unwrap_or(Value::Null),
        FieldClass::Time => DBTime::from_str(raw.as_deref()).value(),
        FieldClass::Text | FieldClass::Other(_) => Value::opt_text(&raw),
    }
}

/// the database field of the class whose name matches case-insensitively (PHP property lookups in templates)
fn db_field_name(class: &str, name: &str) -> Option<String> {
    DataObjectSchema::field_specs(class).into_iter().map(|(f, _)| f).find(|f| f.eq_ignore_ascii_case(name))
}

/// the relation of the class whose name matches case-insensitively (relation methods are PHP methods)
fn relation_name(class: &str, name: &str, names: impl Fn(&str) -> Vec<(String, String)>) -> Option<String> {
    DataObjectSchema::ancestry(class).iter().flat_map(|c| names(c)).map(|(n, _)| n).find(|r| r.eq_ignore_ascii_case(name))
}

/// the belongs_many_many relations of the class itself
fn belongs_many_many_uninherited(class: &str) -> Vec<(String, String)> {
    DataObjectSchema::spec(class).map(|s| s.belongs_many_many.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()).unwrap_or_default()
}

fn arg_strs(args: &[Value], r: &Renderer) -> Vec<String> {
    args.iter().map(|a| a.raw(r)).collect()
}

impl ViewData for DataObjectView {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        self.find(name, None)
    }

    /// a template step: a database field or a value set on the record only as it is spelled, unless the class has
    /// it as a method (template_finds_field)
    fn lookup_as(&self, name: &str, orig: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        if !crate::orm::template_field_methods::template_finds_field(self.0.class(), name, orig) {
            return None;
        }
        self.find(name, Some(orig))
    }

    fn exists(&self) -> bool {
        self.0.exists()
    }
}

impl DataObjectView {
    /// the value of `name` (lower-cased); `orig` is the name as a template spells it
    fn find(&self, name: &str, orig: Option<&str>) -> Option<Value> {
        let o = &self.0;
        let same = |field: &str| match orig {
            Some(orig) => field == orig,
            None => field.eq_ignore_ascii_case(name),
        };
        let class = o.class();
        if name == "exists" {
            return Some(Value::Bool(o.exists()));
        }
        // a get{Name}() method of the class (getTitle(), getMenuTitle()), cast as Text
        if let Some(v) = DataStore::with_current(|ds| o.getter(ds, name)).flatten() {
            return Some(match v {
                PhpValue::Null => Value::Null,
                v => Value::text(v.to_php_string()),
            });
        }
        // getField() cast by castingHelper(): the database field's spec
        if let Some(f) = db_field_name(class, name).filter(|f| same(f)) {
            return Some(o.db_object(&f).map(|d| db_value(&d)).unwrap_or(Value::Null));
        }
        // a has_one: getComponent() (an empty record of the class when none is set)
        if let Some(rel) = relation_name(class, name, DataObjectSchema::has_one_uninherited) {
            let target = DataObjectSchema::has_one_component(class, &rel)?;
            return DataStore::with_current(|ds| match o.get_component(ds, &rel) {
                Ok(Some(c)) => DataObjectView::value(c),
                _ => DataObjectView::value(DataObject::create(ds, &target)),
            });
        }
        // has_many / many_many: the relation list
        if let Some(rel) = relation_name(class, name, DataObjectSchema::has_many_uninherited) {
            return HasManyList::for_relation(o, &rel).and_then(|l| l.list().ok()).map(DataListView::value);
        }
        if let Some(rel) = relation_name(class, name, DataObjectSchema::many_many_uninherited).or_else(|| relation_name(class, name, belongs_many_many_uninherited)) {
            return ManyManyList::for_relation(o, &rel).map(|l| DataListView::value(l.list()));
        }
        match name {
            // DataObject::getClassName(): the ClassName field of an existing class, else the class
            "classname" => Some(Value::text(match o.get_field("ClassName") {
                PhpValue::Str(c) if DataObjectSchema::spec(&c).is_some() => c,
                _ => class.to_string(),
            })),
            // DataObject::getTitle(): Title or Name field, else "#ID" (casting Title => Text)
            "title" => Some(match db_field_name(class, "Title").filter(|f| f == "Title").or_else(|| db_field_name(class, "Name").filter(|f| f == "Name")) {
                Some(f) => match o.get_field(&f) {
                    PhpValue::Null => Value::Null,
                    v => Value::text(v.to_php_string()),
                },
                None => Value::text(format!("#{}", o.id())),
            }),
            // a value set on the record that is no database field (default_cast Text)
            _ => o.record().iter().find(|(k, _)| same(k)).map(|(_, v)| match v {
                PhpValue::Null => Value::Null,
                PhpValue::Int(i) => Value::Int(*i),
                PhpValue::Bool(b) => Value::Bool(*b),
                v => Value::text(v.to_php_string()),
            }),
        }
    }
}

impl DataListView {
    fn records(&self) -> Vec<Value> {
        DataStore::with_current(|ds| self.0.to_vec(ds).unwrap_or_default()).unwrap_or_default().into_iter().map(DataObjectView::value).collect()
    }

    /// sort('Title'), sort('Title', 'DESC'), sort('Title DESC, Sort ASC')
    fn sorted(&self, args: &[String]) -> DataList {
        let mut l = self.0.clone();
        match args {
            [] => l.without_sort(),
            [f, d] => l.sort(f, d),
            [s] => {
                l = l.without_sort();
                for part in s.split(',') {
                    let mut it = part.split_whitespace();
                    if let Some(f) = it.next() {
                        l = l.sort(f.trim_matches('"'), it.next().unwrap_or("ASC"));
                    }
                }
                l
            }
            _ => l,
        }
    }

    /// filter('Field', 'value') / filter('Field:Modifier', 'value') through the search filters
    fn filtered(&self, args: &[String], exclude: bool, any: bool) -> Option<DataList> {
        let [f, v] = args else { return None };
        let filters = [(f.as_str(), PhpValue::Str(v.clone()))];
        let l = self.0.clone();
        match (exclude, any) {
            (false, false) => l.filter_by(&filters),
            (false, true) => l.filter_any_by(&filters),
            (true, false) => l.exclude_by(&filters),
            (true, true) => l.exclude_any_by(&filters),
        }
        .ok()
    }
}

impl ViewData for DataListView {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let a = arg_strs(args, r);
        let l = &self.0;
        let rec = |o: Option<DataObject>| o.map(DataObjectView::value).unwrap_or(Value::Null);
        Some(match name {
            "count" => Value::Int(DataStore::with_current(|ds| l.count(ds).unwrap_or(0))?),
            "exists" => Value::Bool(self.exists()),
            "first" => DataStore::with_current(|ds| rec(l.first(ds).ok().flatten()))?,
            "last" => DataStore::with_current(|ds| rec(l.last(ds).ok().flatten()))?,
            "reverse" => DataListView::value(l.clone().reverse()),
            "sort" | "orderby" => DataListView::value(self.sorted(&a)),
            "limit" => {
                let length = a.first().and_then(|n| n.parse().ok());
                DataListView::value(l.clone().limit_offset(length, a.get(1).and_then(|o| o.parse().ok()).unwrap_or(0)))
            }
            "filter" => DataListView::value(self.filtered(&a, false, false)?),
            "filterany" => DataListView::value(self.filtered(&a, false, true)?),
            "exclude" => DataListView::value(self.filtered(&a, true, false)?),
            "excludeany" => DataListView::value(self.filtered(&a, true, true)?),
            "find" => DataStore::with_current(|ds| rec(l.find(ds, a.first().map(|s| s.as_str()).unwrap_or(""), PhpValue::Str(a.get(1).cloned().unwrap_or_default())).ok().flatten()))?,
            "byid" => DataStore::with_current(|ds| rec(l.by_id(ds, a.first().and_then(|i| i.parse().ok()).unwrap_or(0)).ok().flatten()))?,
            "column" => {
                let col = a.first().cloned().unwrap_or_else(|| "ID".into());
                let vals = DataStore::with_current(|ds| l.column(ds, &col).unwrap_or_default())?;
                Value::List(Rc::new(vals.into_iter().map(|v| match v {
                    PhpValue::Null => Value::Null,
                    PhpValue::Int(i) => Value::Int(i),
                    v => Value::text(v.to_php_string()),
                }).collect()))
            }
            "dataclass" => Value::text(l.data_class()),
            _ => return None,
        })
    }

    fn exists(&self) -> bool {
        DataStore::with_current(|ds| self.0.exists(ds).unwrap_or(false)).unwrap_or(false)
    }

    fn items(&self) -> Option<Vec<Value>> {
        Some(self.records())
    }
}
