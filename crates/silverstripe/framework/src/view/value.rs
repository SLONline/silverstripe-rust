//! Template values – the Rust counterpart of SilverStripe's ViewLayerData / DBField casting.
//!
//! Plain strings returned by models are `Text` (escaped with `Convert::raw2xml` on output, like
//! SS6 default casting), HTML is `Html` (output raw), everything else is cast on output the
//! same way PHP would cast it to a string.

use std::rc::Rc;

use chrono::{NaiveDate, NaiveDateTime};

use super::dbfield::{self, StrKind};
pub use super::dbfield::{icu_format, raw2js, raw2xml};

use super::render::Renderer;

/// Object that can be used as a template scope (DataObject, Controller, ArrayData, ...).
pub trait ViewData {
    /// Look up a property or method. `name` is already lower-cased (PHP methods are
    /// case-insensitive).
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value>;

    /// lookup() of a template step: `orig` is the name as the template writes it, for data whose fields PHP
    /// looks up case-sensitively (`isset($data->$name)`; methods stay case-insensitive)
    fn lookup_as(&self, name: &str, _orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.lookup(name, args, r)
    }

    /// `forTemplate()` – what `$Obj` outputs on its own.
    fn for_template(&self, _r: &Renderer) -> String {
        String::new()
    }

    /// RAW value of a DBField object (comparisons, arguments, `(string)` casts); other objects
    /// use forTemplate().
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        None
    }

    /// `exists()` – used for `<% if $Obj %>`.
    fn exists(&self) -> bool {
        true
    }

    /// The items of an iterable object (an SS_List with methods of its own, e.g. a FieldList) for
    /// `<% loop %>`; None for a plain object
    fn items(&self) -> Option<Vec<Value>> {
        None
    }

    /// whether the object is a ModelData (has exists(), obj(), hasValue(), CSSClasses() …); a plain PHP object
    /// such as Map is not
    fn is_model_data(&self) -> bool {
        true
    }

    /// the ModelData state of the object (failover, dynamic data, obj() cache); None for objects without one
    fn model_data(&self) -> Option<&crate::model::model_data::ModelData> {
        None
    }

    /// `static::class` of a ModelData (CSSClasses(), Debug()); None for objects that are no ModelData
    fn class_name(&self) -> Option<String> {
        None
    }

    /// What `$Debug` (ModelDataDebugger) lists of the object; None when it has nothing to show
    fn debug_info(&self) -> Option<crate::model::model_data_debugger::DebugInfo> {
        None
    }
}

/// A template value: a scalar, a DB field value, an object or a list.
#[derive(Clone)]
pub enum Value {
    /// null
    Null,
    /// a boolean (DBBoolean)
    Bool(bool),
    /// an integer (DBInt)
    Int(i64),
    /// Plain text (DBText / plain PHP string) – XML-escaped on output.
    Text(Rc<str>),
    /// DBVarchar – like Text, with Initial / URL / RTF instead of the DBText summaries.
    Varchar(Rc<str>),
    /// HTML (DBHTMLText / HTMLFragment) – output raw.
    Html(Rc<str>),
    /// DBDate
    Date(NaiveDate),
    /// DBDatetime
    Datetime(NaiveDateTime),
    /// an object (ModelData, a DBField with its own methods, …)
    Obj(Rc<dyn ViewData>),
    /// a list (ArrayList)
    List(Rc<Vec<Value>>),
}

impl Value {
    /// A `Value::Text`.
    pub fn text(s: impl Into<Rc<str>>) -> Value {
        Value::Text(s.into())
    }
    /// A `Value::Varchar`.
    pub fn varchar(s: impl Into<Rc<str>>) -> Value {
        Value::Varchar(s.into())
    }
    /// A `Value::Html`.
    pub fn html(s: impl Into<Rc<str>>) -> Value {
        Value::Html(s.into())
    }
    /// DB `Varchar` column (null stays null)
    pub fn opt_varchar(s: &Option<String>) -> Value {
        match s {
            Some(s) => Value::varchar(s.as_str()),
            None => Value::Null,
        }
    }

    /// A text value of a nullable string (null stays null).
    pub fn opt_text(s: &Option<String>) -> Value {
        match s {
            Some(s) => Value::text(s.as_str()),
            None => Value::Null,
        }
    }

    /// Raw string value (no escaping) – PHP `(string)$value` / `RAW()`.
    pub fn raw(&self, r: &Renderer) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => if *b { "1".into() } else { String::new() },
            Value::Int(i) => i.to_string(),
            Value::Text(s) | Value::Varchar(s) | Value::Html(s) => s.to_string(),
            Value::Date(d) => d.format("%Y-%m-%d").to_string(),
            Value::Datetime(d) => d.format("%Y-%m-%d %H:%M:%S").to_string(),
            Value::Obj(o) => o.raw_value(r).unwrap_or_else(|| o.for_template(r)),
            Value::List(_) => String::new(),
        }
    }

    /// Output in template text (`$Foo`) – forTemplate() of the cast object.
    pub fn output(&self, r: &Renderer) -> String {
        match self {
            // DBString::forTemplate() – nl2br(XML())
            Value::Text(s) | Value::Varchar(s) => dbfield::nl2br(&raw2xml(s)),
            Value::Date(_) | Value::Datetime(_) => raw2xml(&self.raw(r)),
            Value::Obj(o) => o.for_template(r),
            // an array is an ArrayList in the template: ModelData::forTemplate() (MissingTemplateException)
            Value::List(_) => crate::model::model_data::for_template(self.clone(), crate::model::list::array_list::CLASS, r),
            _ => self.raw(r),
        }
    }

    /// `hasValue()` semantics for `<% if $Foo %>`.
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Text(s) | Value::Varchar(s) | Value::Html(s) => !s.is_empty() && &**s != "0",
            Value::Date(_) | Value::Datetime(_) => true,
            Value::Obj(o) => o.exists(),
            Value::List(l) => !l.is_empty(),
        }
    }

    /// Methods available on cast field values and lists (DBField / ArrayList API subset).
    pub fn call(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.call_inner(name, None, args, r)
    }

    /// call() of a template step: `orig` is the name as the template writes it (see ViewData::lookup_as)
    pub fn call_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.call_inner(name, Some(orig), args, r)
    }

    fn call_inner(&self, name: &str, orig: Option<&str>, args: &[Value], r: &Renderer) -> Option<Value> {
        // ViewLayerData::getValueFromData(): a template step on a ModelData goes through its obj() cache
        let cache = match (self, orig) {
            (Value::Obj(o), Some(orig)) => o.model_data().map(|m| (m, orig, args.iter().map(|a| crate::model::model_data::php_arg(a, r)).collect::<Vec<_>>())),
            _ => None,
        };
        if let Some((m, orig, a)) = &cache {
            if let Some(v) = m.obj_cache_get(orig, a) {
                return Some(v);
            }
        }
        let v = self.call_data(name, orig, args, r);
        if let Some((m, orig, a)) = &cache {
            m.obj_cache_set(orig, a, v.clone().unwrap_or(Value::Null));
        }
        // ViewLayerData::getMetaData(): `$Me` is the data itself when it has no such field
        if v.is_none() && name == "me" && !matches!(self, Value::Null) {
            return Some(self.clone());
        }
        // … and `$ClassName` (case-sensitive) a DBClassName of get_class($data)
        if v.is_none() && orig.map_or(name == "classname", |o| o == "ClassName") {
            if let Some(class) = self.php_class() {
                return Some(super::field_type::DBClassName::new(Some(&class), false).value());
            }
        }
        v
    }

    /// get_class() of the value as ViewLayerData holds it (CastingService casts a scalar to its DBField); None
    /// for null and for objects that do not say
    pub fn php_class(&self) -> Option<String> {
        Some(match self {
            Value::Null => return None,
            Value::Bool(_) => "SilverStripe\\ORM\\FieldType\\DBBoolean".into(),
            Value::Int(_) => "SilverStripe\\ORM\\FieldType\\DBInt".into(),
            Value::Text(_) => "SilverStripe\\ORM\\FieldType\\DBText".into(),
            Value::Varchar(_) => "SilverStripe\\ORM\\FieldType\\DBVarchar".into(),
            Value::Html(_) => "SilverStripe\\ORM\\FieldType\\DBHTMLText".into(),
            Value::Date(_) => "SilverStripe\\ORM\\FieldType\\DBDate".into(),
            Value::Datetime(_) => "SilverStripe\\ORM\\FieldType\\DBDatetime".into(),
            Value::Obj(o) => return o.class_name(),
            Value::List(_) => crate::model::list::array_list::CLASS.into(),
        })
    }

    fn call_data(&self, name: &str, orig: Option<&str>, args: &[Value], r: &Renderer) -> Option<Value> {
        match self {
            // the object's own fields and methods, then those of ModelData
            Value::Obj(o) => match orig {
                Some(orig) => o.lookup_as(name, orig, args, r),
                None => o.lookup(name, args, r),
            }
            .or_else(|| o.is_model_data().then(|| crate::model::model_data::method(self, o.as_ref(), name, args, r)).flatten()),
            Value::List(l) => match name {
                "count" => Some(Value::Int(l.len() as i64)),
                "exists" => Some(Value::Bool(!l.is_empty())),
                "first" => l.first().cloned(),
                "last" => l.last().cloned(),
                _ => None,
            },
            Value::Date(d) => dbfield::date_method(&d.and_hms_opt(0, 0, 0).unwrap(), false, name, args, r),
            Value::Datetime(d) => dbfield::date_method(d, true, name, args, r),
            Value::Null => None,
            Value::Text(s) => match name {
                // DBString::exists() – '0' exists
                "exists" => Some(Value::Bool(!s.is_empty())),
                _ => dbfield::string_method(StrKind::Text, s, name, args, r),
            },
            Value::Varchar(s) => match name {
                "exists" => Some(Value::Bool(!s.is_empty())),
                _ => dbfield::string_method(StrKind::Varchar, s, name, args, r),
            },
            Value::Html(s) => match name {
                "exists" => Some(Value::Bool(self.truthy())),
                _ => dbfield::string_method(StrKind::Html, s, name, args, r),
            },
            Value::Int(i) => match name {
                "exists" => Some(Value::Bool(self.truthy())),
                _ => dbfield::int_method(*i, name),
            },
            // CastingService: PHP bool → DBBoolean
            Value::Bool(b) => super::field_type::DBBoolean(*b).call(name, r),
        }
    }
}
