//! `SilverStripe\Dev\FixtureBlueprint` – how FixtureFactory creates a DataObject of one class: defaults
//! (values or callbacks), `=>Class.identifier` references and the relations of the fixture data, and the
//! beforeCreate/afterCreate callbacks.

use std::rc::Rc;

use ::config::value::{ConfigValue, PhpArray};

use crate::core::config::config::Config;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::has_many_list::HasManyList;
use crate::orm::many_many_list::ManyManyList;
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};

/// `$fixtures`: class (or table) => identifier => database ID, in creation order
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fixtures(pub Vec<(String, Vec<(String, i64)>)>);

impl Fixtures {
    /// `$fixtures[$class][$identifier]`: the ID of a fixture
    pub fn get(&self, class: &str, identifier: &str) -> Option<i64> {
        self.0.iter().find(|(c, _)| c == class).and_then(|(_, ids)| ids.iter().find(|(i, _)| i == identifier)).map(|(_, id)| *id)
    }

    /// identifier => ID of the fixtures of a class
    pub fn ids(&self, class: &str) -> Option<&Vec<(String, i64)>> {
        self.0.iter().find(|(c, _)| c == class).map(|(_, ids)| ids)
    }

    /// Records the ID of a fixture (replacing an earlier one of the same identifier)
    pub fn set(&mut self, class: &str, identifier: &str, id: i64) {
        let pos = match self.0.iter().position(|(c, _)| c == class) {
            Some(p) => p,
            None => {
                self.0.push((class.to_string(), Vec::new()));
                self.0.len() - 1
            }
        };
        let ids = &mut self.0[pos].1;
        match ids.iter_mut().find(|(i, _)| i == identifier) {
            Some(e) => e.1 = id,
            None => ids.push((identifier.to_string(), id)),
        }
    }

    /// No fixture recorded
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A default: a value, or a callback `($obj, $data, $fixtures)`
#[derive(Clone)]
pub enum FixtureDefault {
    /// a fixed value
    Value(PhpValue),
    /// a callback `($obj, $data, $fixtures)` returning the value
    Callback(Rc<dyn Fn(&DataObject, &PhpValue, &Fixtures) -> PhpValue>),
}

/// A beforeCreate callback: `($identifier, $data, $fixtures)`
pub type BeforeCreate = Rc<dyn Fn(&str, &mut PhpValue, &mut Fixtures)>;
/// An afterCreate callback: `($obj, $identifier, $data, $fixtures)`
pub type AfterCreate = Rc<dyn Fn(&DataObject, &str, &mut PhpValue, &mut Fixtures)>;

#[derive(Clone)]
/// `FixtureBlueprint`: the name, class, defaults and callbacks of a blueprint
pub struct FixtureBlueprint {
    defaults: Vec<(String, FixtureDefault)>,
    name: String,
    class: String,
    before_create: Vec<BeforeCreate>,
    after_create: Vec<AfterCreate>,
}

fn key_str(k: &Key) -> String {
    match k {
        Key::Int(i) => i.to_string(),
        Key::Str(s) => s.clone(),
    }
}

/// `$data` as field => value pairs (null = none)
fn entries(data: &PhpValue) -> Vec<(String, PhpValue)> {
    match data {
        PhpValue::Array(a) => a.iter().map(|(k, v)| (key_str(k), v.clone())).collect(),
        _ => Vec::new(),
    }
}

fn is_numeric(v: &str) -> bool {
    PhpValue::str(v).is_numeric()
}

impl FixtureBlueprint {
    /// __construct($name, $class = null, $defaults = [])
    pub fn new(name: &str, class: Option<&str>, defaults: Vec<(String, FixtureDefault)>) -> Result<Self, OrmError> {
        let class = class.filter(|c| !c.is_empty()).unwrap_or(name);
        // is_subclass_of($class, DataObject::class)
        let is_data_object = crate::core::class_info::ClassInfo::ancestry(class).iter().any(|(l, _)| l == "silverstripe\\orm\\dataobject")
            && !class.eq_ignore_ascii_case("SilverStripe\\ORM\\DataObject");
        if !is_data_object {
            return Err(OrmError::invalid_argument(format!("Class \"{class}\" is not a valid subclass of DataObject")));
        }
        Ok(FixtureBlueprint { defaults, name: name.to_string(), class: class.to_string(), before_create: Vec::new(), after_create: Vec::new() })
    }

    /// getName()
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// getClass()
    pub fn get_class(&self) -> &str {
        &self.class
    }

    /// setDefaults()
    pub fn set_defaults(&mut self, defaults: Vec<(String, FixtureDefault)>) -> &mut Self {
        self.defaults = defaults;
        self
    }

    /// getDefaults()
    pub fn get_defaults(&self) -> &[(String, FixtureDefault)] {
        &self.defaults
    }

    /// addCallback('beforeCreate', ...)
    pub fn add_before_create(&mut self, callback: BeforeCreate) -> &mut Self {
        self.before_create.push(callback);
        self
    }

    /// addCallback('afterCreate', ...)
    pub fn add_after_create(&mut self, callback: AfterCreate) -> &mut Self {
        self.after_create.push(callback);
        self
    }

    /// removeCallback(): by identity of the Rc
    pub fn remove_before_create(&mut self, callback: &BeforeCreate) -> &mut Self {
        if let Some(p) = self.before_create.iter().position(|c| Rc::ptr_eq(c, callback)) {
            self.before_create.remove(p);
        }
        self
    }

    /// removeCallback('afterCreate', ...): by identity of the Rc
    pub fn remove_after_create(&mut self, callback: &AfterCreate) -> &mut Self {
        if let Some(p) = self.after_create.iter().position(|c| Rc::ptr_eq(c, callback)) {
            self.after_create.remove(p);
        }
        self
    }

    /// createObject($identifier, $data = null, $fixtures = null): validation and the file system
    /// updates are off while the object is written
    pub fn create_object(&self, ds: &DataStore, identifier: &str, data: Option<PhpValue>, fixtures: &Fixtures) -> Result<DataObject, OrmError> {
        Config::nest();
        Config::modify(|c| {
            c.set("SilverStripe\\ORM\\DataObject", Some("validation_enabled"), ConfigValue::Bool(false), PhpArray::new());
            c.set("SilverStripe\\Assets\\File", Some("update_filesystem"), ConfigValue::Bool(false), PhpArray::new());
        });
        let mut data = data.unwrap_or(PhpValue::Null);
        let mut fixtures = fixtures.clone();
        for cb in &self.before_create {
            cb(identifier, &mut data, &mut fixtures);
        }
        let result = self.build(ds, identifier, &data, &mut fixtures);
        Config::unnest();
        let obj = result?;
        for cb in &self.after_create {
            cb(&obj, identifier, &mut data, &mut fixtures);
        }
        Ok(obj)
    }

    fn build(&self, ds: &DataStore, identifier: &str, data: &PhpValue, fixtures: &mut Fixtures) -> Result<DataObject, OrmError> {
        let class = self.class.as_str();
        let mut obj = DataObject::create(ds, class);
        let data = entries(data);
        let get = |name: &str| data.iter().find(|(k, _)| k == name).map(|(_, v)| v);
        if let Some(id) = get("ID") {
            // write(false, true): the manipulation inserts the row with this ID
            obj.set(ds, "ID", PhpValue::Int(id.to_int()));
            // forceInsert: writeBaseRecord() inserts ID, ClassName and Created
            obj.set(ds, "Created", PhpValue::Str(crate::orm::db_now()));
            obj.write(ds)?;
        }
        for (field, default) in &self.defaults {
            if get(field).is_some_and(|v| !matches!(v, PhpValue::Bool(false)) && !v.is_null()) {
                continue;
            }
            let value = match default {
                FixtureDefault::Callback(f) => f(&obj, &PhpValue::Array(data.iter().map(|(k, v)| (Key::Str(k.clone()), v.clone())).collect()), fixtures),
                FixtureDefault::Value(v) => v.clone(),
            };
            obj.set(ds, field, value);
        }
        let is_relation = |name: &str| {
            DataObjectSchema::many_many_component(class, name).is_some()
                || DataObjectSchema::has_many_component(class, name).is_some()
                || DataObjectSchema::has_one_component(class, name).is_some()
        };
        for (field, value) in &data {
            if is_relation(field) {
                continue;
            }
            // setValue()
            let v = Self::parse_value(value, fixtures, &mut None)?;
            obj.set(ds, field, v);
        }
        obj.write(ds)?;
        fixtures.set(class, identifier, obj.id());

        for (field, value) in &data {
            let many_many = DataObjectSchema::many_many_component(class, field);
            let has_many = DataObjectSchema::has_many_component(class, field);
            if many_many.is_some() && has_many.is_some() {
                return Err(OrmError::invalid_argument(format!("{field} is both many_many and has_many")));
            }
            if many_many.is_some() || has_many.is_some() {
                obj.write(ds)?;
                if let (PhpValue::Array(items), Some(_)) = (value, &many_many) {
                    let list = ManyManyList::for_relation(&obj, field).ok_or_else(|| OrmError::logic(format!("no many_many {field}")))?;
                    for (_, rel) in items {
                        let (item, extra) = match rel {
                            PhpValue::Array(r) if !r.is_empty() => {
                                let first = r[0].1.clone();
                                if r.len() == 1 && matches!(first, PhpValue::Array(_)) {
                                    (PhpValue::str(key_str(&r[0].0)), entries(&first))
                                } else {
                                    (PhpValue::str(key_str(&r[0].0)), r[1..].iter().map(|(k, v)| (key_str(k), v.clone())).collect())
                                }
                            }
                            other => (other.clone(), Vec::new()),
                        };
                        let id = Self::parse_value(&item, fixtures, &mut None)?.to_int();
                        list.add_with_extra_fields(ds, id, &extra)?;
                    }
                } else {
                    let items: Vec<PhpValue> = match value {
                        PhpValue::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
                        v => regex::Regex::new(" *, *").unwrap().split(v.to_php_string().trim()).map(PhpValue::str).collect(),
                    };
                    let reference = regex::Regex::new(r"^=>[^.]+\.[^.]+").unwrap();
                    let mut parsed = Vec::new();
                    for item in &items {
                        let s = item.to_php_string();
                        if !is_numeric(&s) && !reference.is_match(&s) {
                            return Err(OrmError::invalid_argument(format!("Invalid format for relation \"{field}\" on class \"{class}\" (\"{s}\")")));
                        }
                        parsed.push(Self::parse_value(item, fixtures, &mut None)?.to_int());
                    }
                    if has_many.is_some() {
                        // setByIDList(): remove what is not listed, add the rest
                        let list = HasManyList::for_relation(&obj, field).ok_or_else(|| OrmError::logic(format!("no has_many {field}")))?;
                        let current: Vec<i64> = list.list()?.to_vec(ds)?.iter().map(|o| o.id()).collect();
                        let remove: Vec<i64> = current.iter().copied().filter(|i| !parsed.contains(i)).collect();
                        if !remove.is_empty() {
                            list.remove_many(ds, &remove)?;
                        }
                        let (child, _) = has_many.clone().unwrap();
                        for id in parsed.iter().filter(|i| !current.contains(i)) {
                            if let Some(mut item) = DataObject::get_by_id(ds, &child, *id)? {
                                list.add(ds, &mut item)?;
                            }
                        }
                    } else {
                        ManyManyList::for_relation(&obj, field).ok_or_else(|| OrmError::logic(format!("no many_many {field}")))?.set_by_id_list(ds, &parsed)?;
                    }
                }
            } else {
                let has_one = field.strip_suffix("ID").unwrap_or(field);
                if let Some(class_name) = DataObjectSchema::has_one_component(class, has_one) {
                    let mut field_class = None;
                    let id = Self::parse_value(value, fixtures, &mut field_class)?;
                    obj.set(ds, &format!("{has_one}ID"), id);
                    if class_name == "SilverStripe\\ORM\\DataObject" {
                        obj.set(ds, &format!("{has_one}Class"), field_class.map(PhpValue::Str).unwrap_or(PhpValue::Null));
                    }
                }
            }
        }
        obj.write(ds)?;
        if let Some(v) = get("LastEdited") {
            self.override_field(ds, &mut obj, "LastEdited", v, fixtures)?;
        }
        Ok(obj)
    }

    /// parseValue(): `=>Class.identifier` is the ID of that fixture (`class` set to the class)
    pub fn parse_value(value: &PhpValue, fixtures: &Fixtures, class: &mut Option<String>) -> Result<PhpValue, OrmError> {
        let s = match value {
            PhpValue::Str(s) => s.as_str(),
            _ => return Ok(value.clone()),
        };
        let Some(rest) = s.strip_prefix("=>") else { return Ok(value.clone()) };
        let (c, identifier) = rest.split_once('.').unwrap_or((rest, ""));
        *class = Some(c.to_string());
        match fixtures.get(c, identifier) {
            Some(id) => Ok(PhpValue::Int(id)),
            None if !fixtures.is_empty() => Err(OrmError::invalid_argument(format!("No fixture definitions found for \"{s}\""))),
            None => Ok(PhpValue::Null),
        }
    }

    /// overrideField(): a direct update of the field's table, bypassing write()
    fn override_field(&self, ds: &DataStore, obj: &mut DataObject, field: &str, value: &PhpValue, fixtures: &Fixtures) -> Result<(), OrmError> {
        let table = DataObjectSchema::table_for_field(obj.class(), field).unwrap_or_else(|| DataObjectSchema::base_data_table(obj.class()));
        let value = Self::parse_value(value, fixtures, &mut None)?;
        ds.prepared_exec(&format!("UPDATE \"{table}\" SET \"{field}\" = ? WHERE \"ID\" = ?"), &[value.clone(), PhpValue::Int(obj.id())]).map_err(OrmError::db)?;
        obj.set(ds, field, value);
        Ok(())
    }
}
