//! `SilverStripe\Dev\FixtureFactory` – creates fixture objects from blueprints, remembers their IDs by
//! class and identifier for `=>Class.identifier` references, and clears them again.

use crate::core::class_info::ClassInfo;
use crate::dev::fixture_blueprint::{FixtureBlueprint, FixtureDefault, Fixtures};
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};

#[derive(Clone, Default)]
/// `FixtureFactory`: the blueprints by name and the IDs of the created fixtures
pub struct FixtureFactory {
    fixtures: Fixtures,
    blueprints: Vec<(String, FixtureBlueprint)>,
}

impl FixtureFactory {
    /// A factory without blueprints or fixtures
    pub fn new() -> Self {
        Self::default()
    }

    /// define($name, $defaults): a blueprint of the class `$name` with the defaults
    pub fn define(&mut self, name: &str, defaults: Vec<(String, FixtureDefault)>) -> Result<&mut Self, OrmError> {
        let bp = FixtureBlueprint::new(name, Some(name), defaults)?;
        self.set_blueprint(name, bp);
        Ok(self)
    }

    /// define($name, FixtureBlueprint $blueprint)
    pub fn define_blueprint(&mut self, name: &str, blueprint: FixtureBlueprint) -> &mut Self {
        self.set_blueprint(name, blueprint);
        self
    }

    fn set_blueprint(&mut self, name: &str, bp: FixtureBlueprint) {
        match self.blueprints.iter_mut().find(|(n, _)| n == name) {
            Some(e) => e.1 = bp,
            None => self.blueprints.push((name.to_string(), bp)),
        }
    }

    /// createObject($name, $identifier, $data = null)
    pub fn create_object(&mut self, ds: &DataStore, name: &str, identifier: &str, data: Option<PhpValue>) -> Result<DataObject, OrmError> {
        if self.get_blueprint(name).is_none() {
            let bp = FixtureBlueprint::new(name, None, Vec::new())?;
            self.set_blueprint(name, bp);
        }
        let bp = self.get_blueprint(name).cloned().unwrap();
        let obj = bp.create_object(ds, identifier, data, &self.fixtures)?;
        self.fixtures.set(bp.get_class(), identifier, obj.id());
        Ok(obj)
    }

    /// createRaw($table, $identifier, $data): an INSERT of the values into the table
    pub fn create_raw(&mut self, ds: &DataStore, table: &str, identifier: &str, data: &PhpValue) -> Result<i64, OrmError> {
        let mut columns = Vec::new();
        let mut values = Vec::new();
        if let PhpValue::Array(a) = data {
            for (k, v) in a {
                columns.push(format!("\"{}\"", match k {
                    Key::Int(i) => i.to_string(),
                    Key::Str(s) => s.clone(),
                }));
                values.push(self.parse_value(v)?);
            }
        }
        let sql = format!("INSERT INTO \"{table}\" ({}) VALUES ({})", columns.join(", "), vec!["?"; values.len()].join(", "));
        let (_, id) = ds.prepared_exec(&sql, &values).map_err(OrmError::db)?;
        let id = id as i64;
        self.fixtures.set(table, identifier, id);
        Ok(id)
    }

    /// getId(): None for false
    pub fn get_id(&self, class: &str, identifier: &str) -> Option<i64> {
        self.fixtures.get(class, identifier)
    }

    /// getIds()
    pub fn get_ids(&self, class: &str) -> Option<&Vec<(String, i64)>> {
        self.fixtures.ids(class)
    }

    /// setId()
    pub fn set_id(&mut self, class: &str, identifier: &str, id: i64) -> &mut Self {
        self.fixtures.set(class, identifier, id);
        self
    }

    /// get($class, $identifier): the record; a table name stands for its class
    pub fn get(&self, ds: &DataStore, class: &str, identifier: &str) -> Result<Option<DataObject>, OrmError> {
        let Some(id) = self.get_id(class, identifier).filter(|i| *i != 0) else { return Ok(None) };
        let class = if ClassInfo::exists(class) {
            class.to_string()
        } else {
            DataObjectSchema::get_table_names()
                .into_iter()
                .find(|(_, t)| t == class)
                .map(|(c, _)| c)
                .ok_or_else(|| OrmError::logic(format!("'{class}' is neither a class nor a table name")))?
        };
        DataObject::get_by_id(ds, &class, id)
    }

    /// getFixtures()
    pub fn get_fixtures(&self) -> &Fixtures {
        &self.fixtures
    }

    /// clear($limitToClass = null, $metadata = false): deletes the fixture records
    pub fn clear(&mut self, ds: &DataStore, limit_to_class: Option<&str>, metadata: bool) -> Result<(), OrmError> {
        let classes: Vec<String> = match limit_to_class {
            Some(c) => vec![c.to_string()],
            None => self.fixtures.0.iter().map(|(c, _)| c.clone()).collect(),
        };
        for class in classes {
            let ids = self.fixtures.ids(&class).cloned().unwrap_or_default();
            for (_, db_id) in &ids {
                if ClassInfo::exists(&class) {
                    if let Some(mut instance) = DataObject::get_by_id(ds, &class, *db_id)? {
                        instance.delete(ds)?;
                    }
                } else {
                    ds.prepared_exec(&format!("DELETE FROM \"{class}\" WHERE (\"{class}\".\"ID\" = ?)"), &[PhpValue::Int(*db_id)]).map_err(OrmError::db)?;
                }
            }
            if metadata {
                if let Some(e) = self.fixtures.0.iter_mut().find(|(c, _)| *c == class) {
                    e.1.clear();
                }
            }
        }
        Ok(())
    }

    /// getBlueprints()
    pub fn get_blueprints(&self) -> &[(String, FixtureBlueprint)] {
        &self.blueprints
    }

    /// getBlueprint()
    pub fn get_blueprint(&self, name: &str) -> Option<&FixtureBlueprint> {
        self.blueprints.iter().find(|(n, _)| n == name).map(|(_, b)| b)
    }

    /// getBlueprint() for changes (callbacks, defaults)
    pub fn get_blueprint_mut(&mut self, name: &str) -> Option<&mut FixtureBlueprint> {
        self.blueprints.iter_mut().find(|(n, _)| n == name).map(|(_, b)| b)
    }

    /// parseValue(): `=>Class.identifier` must name a known fixture
    fn parse_value(&self, value: &PhpValue) -> Result<PhpValue, OrmError> {
        let Some(rest) = value.as_str().and_then(|s| s.strip_prefix("=>")) else { return Ok(value.clone()) };
        let Some((class, identifier)) = rest.split_once('.') else {
            return Err(OrmError::logic(format!("Bad fixture lookup identifier: {}", value.to_php_string())));
        };
        match self.fixtures.get(class, identifier) {
            Some(id) => Ok(PhpValue::Int(id)),
            None if !self.fixtures.is_empty() => {
                Err(OrmError::invalid_argument(format!("No fixture definitions found for \"{}\"", value.to_php_string())))
            }
            None => Ok(PhpValue::Null),
        }
    }
}
