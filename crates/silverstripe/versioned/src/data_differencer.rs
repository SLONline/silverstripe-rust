//! `SilverStripe\Versioned\DataDifferencer`: the differences between two records (usually two versions of one
//! record) as HTML (HtmlDiff::compareHtml()).
//!
//! DBHTMLText::forTemplate() parses the shortcodes of the content with the default ShortcodeParser, whose
//! handlers need the request (links, images): the caller passes them as `html_raw` (the identity without one).

use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::view::dbfield::{nl2br, raw2xml};
use framework::view::parsers::html_diff::compare_html;

const IMAGE_CLASS: &str = "SilverStripe\\Assets\\Image";

/// `SilverStripe\Versioned\DataDifferencer`: the differences between two versions of a record.
pub struct DataDifferencer<'a> {
    from_record: Option<DataObject>,
    to_record: Option<DataObject>,
    ignored_fields: Vec<String>,
    /// DBHTMLText::RAW() of a value (shortcode processing)
    html_raw: &'a dyn Fn(&str) -> String,
}

/// diffedData(): the cloned record and the fields it holds an HTMLFragment diff in
#[derive(Clone, Debug)]
pub struct DiffedData {
    /// The cloned record holding the diffs.
    pub object: DataObject,
    /// the fields set to `DBField::create_field('HTMLFragment', …)`, in the order they were set
    pub html_fields: Vec<String>,
}

impl DiffedData {
    fn set(&mut self, f: &str, html: String) {
        self.object.set_field(f, PhpValue::Str(html));
        if !self.html_fields.iter().any(|x| x == f) {
            self.html_fields.push(f.to_string());
        }
    }
}

/// One item of ChangedFields()
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedField {
    /// The field name.
    pub name: String,
    /// The field title.
    pub title: String,
    /// The diff (HTML).
    pub diff: String,
    /// The value of the older version.
    pub from: Option<PhpValue>,
    /// The value of the newer version.
    pub to: Option<PhpValue>,
}

fn identity(s: &str) -> String {
    s.to_string()
}

/// DataObject::toMap(): the record without NULL values (and without the Rust-side query markers)
fn to_map(o: &DataObject) -> Vec<(String, PhpValue)> {
    o.record().iter().filter(|(k, v)| !v.is_null() && !k.starts_with("__")).cloned().collect()
}

/// `$record->$field` (NULL for a field the record doesn't have)
fn field(o: &DataObject, name: &str) -> PhpValue {
    o.get_field(name)
}

/// the escape type of a field spec ('xml' for the HTML types, 'raw' otherwise)
fn is_html_spec(spec: &str) -> bool {
    let ty = spec.split('(').next().unwrap_or(spec);
    matches!(ty, "HTMLText" | "HTMLVarchar" | "HTMLFragment" | "DBHTMLText" | "DBHTMLVarchar")
}

impl<'a> DataDifferencer<'a> {
    /// __construct($fromRecord, $toRecord)
    pub fn new(from_record: Option<DataObject>, to_record: Option<DataObject>) -> DataDifferencer<'static> {
        DataDifferencer { from_record, to_record, ignored_fields: vec!["ID".into(), "Version".into(), "RecordID".into()], html_raw: &identity }
    }

    /// the shortcode processing of DBHTMLText::RAW()
    pub fn with_html_raw<'b>(self, html_raw: &'b dyn Fn(&str) -> String) -> DataDifferencer<'b> {
        DataDifferencer { from_record: self.from_record, to_record: self.to_record, ignored_fields: self.ignored_fields, html_raw }
    }

    /// ignoreFields(): fields to leave out of the comparison
    pub fn ignore_fields(mut self, ignored_fields: &[&str]) -> Self {
        self.ignored_fields.extend(ignored_fields.iter().map(|f| f.to_string()));
        self
    }

    fn ignored(&self, f: &str) -> bool {
        self.ignored_fields.iter().any(|x| x == f)
    }

    /// `$record->obj($field)?->forTemplate()`: the field cast by its DB spec, else the casting config
    /// (Versioned.casting for the `_Versions` columns), else by the type of the value (CastingService)
    fn for_template(&self, o: &DataObject, name: &str) -> String {
        let v = field(o, name);
        let raw = if v.is_null() { String::new() } else { v.to_php_string() };
        let spec = DataObjectSchema::field_spec(o.class(), name).or_else(|| {
            crate::versioned::versioned_of(o.class())
                .and_then(|_| VERSIONED_CASTING.iter().find(|(f, _)| f.eq_ignore_ascii_case(name)))
                .map(|(_, c)| c.to_string())
        });
        match spec {
            // DBHTMLText / DBHTMLVarchar: RAW() without XML encoding
            Some(spec) if is_html_spec(&spec) => (self.html_raw)(&raw),
            // DBString (Varchar, Text, Enum, ClassName …): nl2br(XML())
            Some(spec) if is_string_spec(&spec) => nl2br(&raw2xml(&raw)),
            // DBBoolean: the value as a bool ('1' or '')
            Some(spec) if spec.starts_with("Boolean") => boolean_xml(&v),
            // DBField::forTemplate(): XML()
            Some(_) => raw2xml(&raw),
            // the type of the value: bool → DBBoolean, int / float → XML(), string → DBText
            None => match v {
                PhpValue::Bool(_) => boolean_xml(&v),
                PhpValue::Int(_) | PhpValue::Float(_) => raw2xml(&raw),
                _ => nl2br(&raw2xml(&raw)),
            },
        }
    }

    /// DataObject::hasOne(): the has_one relations of the class and its ancestors, with their classes
    fn has_one(o: &DataObject) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        for c in DataObjectSchema::ancestry(o.class()).iter().rev() {
            for (n, cls) in DataObjectSchema::has_one_uninherited(c) {
                if !out.iter().any(|(k, _)| *k == n) {
                    out.push((n, cls));
                }
            }
        }
        out
    }

    /// getObjectDisplay(): the title of a related object ('' if it isn't saved)
    fn object_display(&self, object: Option<&DataObject>) -> String {
        let Some(object) = object.filter(|o| o.is_in_db()) else { return String::new() };
        // Use image tag (Image::getTag() is not ported: the image's title)
        self.for_template(object, "Title")
    }

    /// diffedData(): a clone of the from record whose changed fields hold their HTML diff
    pub fn diffed_data(&self, ds: &DataStore) -> Result<DiffedData, OrmError> {
        // `clone $this->toRecord` without a from record, `$this->toRecord->toMap()` with one
        let to = self.to_record.as_ref().ok_or_else(|| {
            OrmError::logic(if self.from_record.is_some() {
                "Call to a member function toMap() on null"
            } else {
                "clone(): Argument #1 ($object) must be of type object, null given"
            })
        })?;
        let (diffed, fields) = match &self.from_record {
            Some(from) => {
                // `$diffed->toMap() + $this->toRecord->toMap()`: the keys of both, the from record's first
                let mut keys: Vec<String> = to_map(from).into_iter().map(|(k, _)| k).collect();
                for (k, _) in to_map(to) {
                    if !keys.contains(&k) {
                        keys.push(k);
                    }
                }
                (from.clone(), keys)
            }
            None => (to.clone(), to_map(to).into_iter().map(|(k, _)| k).collect()),
        };
        // `array_merge($this->fromRecord->hasOne(), …)` on a null from record
        let from_record = self.from_record.as_ref().ok_or_else(|| OrmError::logic("Call to a member function hasOne() on null"))?;
        let mut diffed = DiffedData { object: diffed, html_fields: vec![] };
        let mut has_ones = Self::has_one(from_record);
        for (n, c) in Self::has_one(to) {
            match has_ones.iter_mut().find(|(k, _)| *k == n) {
                Some(e) => e.1 = c,
                None => has_ones.push((n, c)),
            }
        }
        // Loop through properties
        for f in &fields {
            if self.ignored(f) || has_ones.iter().any(|(k, _)| k == f) {
                continue;
            }
            let to_value = self.for_template(to, f);
            let from_value = self.for_template(from_record, f);
            // Show changes between the two, if any exist
            if !PhpValue::Str(from_value.clone()).loose_eq(&PhpValue::Str(to_value.clone())) {
                diffed.set(f, compare_html(&from_value, &to_value, false));
            }
        }
        // Loop through has_one
        for (rel_name, rel_spec) in &has_ones {
            if self.ignored(rel_name) {
                continue;
            }
            let rel_field = format!("{rel_name}ID");
            // Using relation name instead of database column name, because of FileField etc.
            let is_image = DataObjectSchema::ancestry(rel_spec).iter().any(|c| c == IMAGE_CLASS);
            let set_field = if is_image { rel_name.clone() } else { rel_field.clone() };
            let to_title = self.object_display(to.get_component(ds, rel_name)?.as_ref());
            if !field(from_record, &rel_field).loose_eq(&field(to, &rel_field)) {
                let from_title = self.object_display(from_record.get_component(ds, rel_name)?.as_ref());
                diffed.set(&set_field, compare_html(&from_title, &to_title, false));
            }
        }
        Ok(diffed)
    }

    /// ChangedFields(): the changed fields with their label (`fieldLabel()` of the base record) and diff
    pub fn changed_fields(&self, field_label: &dyn Fn(&DataObject, &str) -> String) -> Vec<ChangedField> {
        let Some(base) = self.from_record.as_ref().or(self.to_record.as_ref()) else { return vec![] };
        let Some(to) = self.to_record.as_ref() else { return vec![] };
        let mut out = vec![];
        for f in self.changed_field_names() {
            // Only show HTML diffs for fields which allow HTML values in the first place
            let html = DataObjectSchema::field_spec(to.class(), &f).is_some_and(|s| is_html_spec(&s));
            let str_of = |v: PhpValue| if v.is_null() { String::new() } else { v.to_php_string() };
            let diff = match &self.from_record {
                Some(from) => compare_html(&str_of(field(from, &f)), &str_of(field(to, &f)), !html),
                None if html => format!("<ins>{}</ins>", str_of(field(to, &f))),
                None => format!("<ins>{}</ins>", raw2xml(&str_of(field(to, &f)))),
            };
            out.push(ChangedField {
                title: field_label(base, &f),
                diff,
                from: self.from_record.as_ref().map(|r| field(r, &f)),
                to: Some(field(to, &f)),
                name: f,
            });
        }
        out
    }

    /// changedFieldNames(): the fields of the base record whose value differs
    pub fn changed_field_names(&self) -> Vec<String> {
        let Some(base) = self.from_record.as_ref().or(self.to_record.as_ref()) else { return vec![] };
        let mut out = vec![];
        for (f, _) in to_map(base) {
            if self.ignored(&f) {
                continue;
            }
            let changed = match (&self.from_record, &self.to_record) {
                (Some(from), Some(to)) => !field(from, &f).loose_eq(&field(to, &f)),
                (Some(from), None) => !field(from, &f).loose_eq(&PhpValue::Null),
                (None, _) => true,
            };
            if changed {
                out.push(f);
            }
        }
        out
    }
}

/// Versioned.casting
const VERSIONED_CASTING: &[(&str, &str)] = &[
    ("RecordID", "Int"),
    ("WasPublished", "Boolean"),
    ("WasDeleted", "Boolean"),
    ("WasDraft", "Boolean"),
    ("AuthorID", "Int"),
    ("PublisherID", "Int"),
];

/// DBBoolean::forTemplate(): XML() of the value after convertBooleanLikeValue()
fn boolean_xml(v: &PhpValue) -> String {
    let converted = match v {
        PhpValue::Str(s) => match s.to_ascii_lowercase().as_str() {
            "false" | "f" | "0" | "" => PhpValue::Bool(false),
            "true" | "t" | "1" => PhpValue::Bool(true),
            _ => v.clone(),
        },
        PhpValue::Int(0) => PhpValue::Bool(false),
        PhpValue::Int(1) => PhpValue::Bool(true),
        other => other.clone(),
    };
    match converted {
        PhpValue::Bool(true) => "1".into(),
        PhpValue::Bool(false) | PhpValue::Null => String::new(),
        other => raw2xml(&other.to_php_string()),
    }
}

/// DBString subclasses (forTemplate() adds nl2br)
fn is_string_spec(spec: &str) -> bool {
    let ty = spec.split('(').next().unwrap_or(spec);
    matches!(ty, "Varchar" | "Text" | "Enum" | "DBClassName" | "MultiEnum" | "DBVarchar" | "DBText" | "DBEnum" | "Locale")
}
