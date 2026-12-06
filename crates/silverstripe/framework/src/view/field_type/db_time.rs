//! SilverStripe\ORM\FieldType\DBTime (template methods)

use std::rc::Rc;

use chrono::{NaiveDateTime, NaiveTime};

use crate::view::dbfield::{field_method, icu_format_with, now, raw2xml};
use crate::view::i18n::locale_data;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `DBTime` as a template value.
#[derive(Clone, Debug)]
pub struct DBTime {
    /// the time (None for null or an unparsable value)
    pub value: Option<NaiveTime>,
}

impl DBTime {
    /// `DBTime::ISO_TIME`: the ICU pattern of the ISO time format.
    pub const ISO_TIME: &'static str = "HH:mm:ss";

    /// A DBTime of `value`.
    pub fn new(value: Option<NaiveTime>) -> Self {
        DBTime { value }
    }

    /// DBTime::setValue() for `HH:mm:ss` / `HH:mm` strings (DB values)
    pub fn from_str(value: Option<&str>) -> Self {
        let value = value.filter(|s| !s.is_empty()).and_then(|s| {
            NaiveTime::parse_from_str(s.trim(), "%H:%M:%S").or_else(|_| NaiveTime::parse_from_str(s.trim(), "%H:%M")).ok()
        });
        DBTime::new(value)
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// getTimestamp() – the time on today's date
    fn timestamp(&self) -> Option<NaiveDateTime> {
        self.value.map(|t| now().date().and_time(t))
    }

    fn raw(&self) -> String {
        self.value.map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default()
    }

    fn format_with(&self, pattern: impl FnOnce(&crate::view::i18n::LocaleData) -> String, r: &Renderer) -> String {
        let Some(ts) = self.timestamp() else { return String::new() };
        let ld = locale_data(r.engine.locale());
        icu_format_with(&ts, &pattern(ld), ld)
    }

    /// DBTime::Short()
    pub fn short(&self, r: &Renderer) -> String {
        self.format_with(|ld| ld.time_short.to_string(), r)
    }

    /// DBTime::Nice()
    pub fn nice(&self, r: &Renderer) -> String {
        self.format_with(|ld| ld.time_medium.to_string(), r)
    }

    /// DBTime::Format()
    pub fn format(&self, format: &str, r: &Renderer) -> String {
        self.format_with(|_| format.to_string(), r)
    }
}

impl ViewData for DBTime {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "short" => Some(Value::text(self.short(r))),
            "nice" => Some(Value::text(self.nice(r))),
            "format" => {
                let f = args.first().map(|a| a.raw(r)).unwrap_or_default();
                Some(Value::text(self.format(&f, r)))
            }
            "exists" => Some(Value::Bool(self.value.is_some())),
            _ => field_method(&self.raw(), name),
        }
    }
    fn for_template(&self, _r: &Renderer) -> String {
        raw2xml(&self.raw())
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.raw())
    }
    fn exists(&self) -> bool {
        self.value.is_some()
    }
}
