//! `SilverStripe\Dev\YamlFixture` – a YAML fixture (a file under the base folder or a string with a
//! newline): `Class: identifier: field: value`, written into a FixtureFactory (a key that is not a class
//! is a table, inserted raw).

use std::path::{Path, PathBuf};

use yaml_rust2::parser::{Event, EventReceiver, Parser};
use yaml_rust2::scanner::TScalarStyle;
use yaml_rust2::Yaml;

use crate::core::class_info::ClassInfo;
use crate::dev::fixture_factory::FixtureFactory;
use crate::orm::data_object::OrmError;
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};

/// `SilverStripe\Dev\YamlFixture`: a fixture file or string
pub struct YamlFixture {
    fixture_file: Option<PathBuf>,
    fixture_string: Option<String>,
}

/// Symfony Yaml Parser::parse() values as PHP values
pub fn yaml_to_php(y: &Yaml) -> PhpValue {
    match y {
        Yaml::Real(s) => s.parse::<f64>().map(PhpValue::Float).unwrap_or_else(|_| PhpValue::str(s.as_str())),
        Yaml::Integer(i) => PhpValue::Int(*i),
        Yaml::String(s) => PhpValue::str(s.as_str()),
        Yaml::Boolean(b) => PhpValue::Bool(*b),
        Yaml::Array(a) => PhpValue::Array(a.iter().enumerate().map(|(i, v)| (Key::Int(i as i64), yaml_to_php(v))).collect()),
        Yaml::Hash(h) => PhpValue::Array(
            h.iter()
                .map(|(k, v)| {
                    let key = match k {
                        Yaml::Integer(i) => Key::Int(*i),
                        Yaml::String(s) => match s.parse::<i64>() {
                            Ok(i) if i.to_string() == *s => Key::Int(i),
                            _ => Key::Str(s.clone()),
                        },
                        Yaml::Boolean(b) => Key::Int(*b as i64),
                        Yaml::Null => Key::Str(String::new()),
                        other => Key::Str(yaml_to_php(other).to_php_string()),
                    };
                    (key, yaml_to_php(v))
                })
                .collect(),
        ),
        _ => PhpValue::Null,
    }
}

/// A plain scalar as Symfony Yaml Inline::evaluateScalar() (flags 0): null, booleans, numbers and
/// timestamps (an int, UTC when no zone is given); quoted scalars stay strings
pub fn evaluate_plain_scalar(s: &str) -> PhpValue {
    match s.to_ascii_lowercase().as_str() {
        "" | "~" | "null" => return PhpValue::Null,
        "true" => return PhpValue::Bool(true),
        "false" => return PhpValue::Bool(false),
        ".inf" | "+.inf" => return PhpValue::Float(f64::INFINITY),
        "-.inf" => return PhpValue::Float(f64::NEG_INFINITY),
        ".nan" => return PhpValue::Float(f64::NAN),
        _ => {}
    }
    let plain = s.replace('_', "");
    if regex::Regex::new(r"^[-+]?[0-9]+$").unwrap().is_match(s) {
        if let Ok(i) = s.parse::<i64>() {
            // a leading zero is octal in YAML 1.1 (Symfony: octdec) – keep as string otherwise
            if s.trim_start_matches(['-', '+']).starts_with('0') && s.trim_start_matches(['-', '+']).len() > 1 {
                return i64::from_str_radix(s.trim_start_matches(['-', '+']), 8)
                    .map(|v| PhpValue::Int(if s.starts_with('-') { -v } else { v }))
                    .unwrap_or_else(|_| PhpValue::str(s));
            }
            return PhpValue::Int(i);
        }
        return PhpValue::Float(plain.parse().unwrap_or(0.0));
    }
    if let Some(h) = s.strip_prefix("0x") {
        if let Ok(v) = i64::from_str_radix(h, 16) {
            return PhpValue::Int(v);
        }
    }
    if let Some(o) = s.strip_prefix("0o") {
        if let Ok(v) = i64::from_str_radix(o, 8) {
            return PhpValue::Int(v);
        }
    }
    if regex::Regex::new(r"^[-+]?(\.[0-9]+|[0-9][0-9_]*(\.[0-9_]*)?)([eE][-+]?[0-9]+)?$").unwrap().is_match(s) && s.contains(['.', 'e', 'E']) {
        if let Ok(f) = plain.parse::<f64>() {
            return PhpValue::Float(f);
        }
    }
    let ts = regex::Regex::new(
        r"^([0-9]{4})-([0-9][0-9]?)-([0-9][0-9]?)(?:(?:[Tt]|[ \t]+)([0-9][0-9]?):([0-9][0-9]):([0-9][0-9])(?:\.([0-9]*))?(?:[ \t]*(Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)?$",
    )
    .unwrap();
    if let Some(c) = ts.captures(s) {
        let n = |i: usize| c.get(i).map(|m| m.as_str().parse::<u32>().unwrap_or(0)).unwrap_or(0);
        if let Some(date) = chrono::NaiveDate::from_ymd_opt(n(1) as i32, n(2), n(3)) {
            let dt = date.and_hms_opt(n(4), n(5), n(6)).unwrap_or_default();
            let offset = match c.get(8).map(|m| m.as_str()) {
                None | Some("Z") => 0,
                Some(z) => {
                    let sign = if z.starts_with('-') { -1 } else { 1 };
                    let (h, m) = z[1..].split_once(':').unwrap_or((&z[1..], "0"));
                    sign * (h.parse::<i64>().unwrap_or(0) * 3600 + m.parse::<i64>().unwrap_or(0) * 60)
                }
            };
            return PhpValue::Int(dt.and_utc().timestamp() - offset);
        }
    }
    PhpValue::str(s)
}

enum Node {
    Seq(Vec<(Key, PhpValue)>),
    Map(Vec<(Key, PhpValue)>, Option<Key>),
}

/// Builds the PHP value of the first document from parser events
#[derive(Default)]
struct Builder {
    stack: Vec<Node>,
    anchors: Vec<(usize, PhpValue)>,
    anchor_stack: Vec<usize>,
    root: Option<PhpValue>,
}

fn to_key(v: &PhpValue) -> Key {
    match v {
        PhpValue::Int(i) => Key::Int(*i),
        PhpValue::Bool(b) => Key::Int(*b as i64),
        PhpValue::Null => Key::Str(String::new()),
        PhpValue::Str(s) => match s.parse::<i64>() {
            Ok(i) if i.to_string() == *s => Key::Int(i),
            _ => Key::Str(s.clone()),
        },
        other => Key::Str(other.to_php_string()),
    }
}

impl Builder {
    fn push_value(&mut self, v: PhpValue) {
        match self.stack.last_mut() {
            None => {
                if self.root.is_none() {
                    self.root = Some(v)
                }
            }
            Some(Node::Seq(items)) => {
                let i = items.len() as i64;
                items.push((Key::Int(i), v));
            }
            Some(Node::Map(items, key)) => match key.take() {
                None => *key = Some(to_key(&v)),
                Some(k) => match items.iter_mut().find(|(e, _)| *e == k) {
                    Some(e) => e.1 = v,
                    None => items.push((k, v)),
                },
            },
        }
    }
}

impl EventReceiver for Builder {
    fn on_event(&mut self, ev: Event) {
        match ev {
            Event::Scalar(s, style, anchor, _) => {
                let v = if style == TScalarStyle::Plain { evaluate_plain_scalar(&s) } else { PhpValue::Str(s) };
                if anchor > 0 {
                    self.anchors.push((anchor, v.clone()));
                }
                self.push_value(v);
            }
            Event::SequenceStart(anchor, _) => {
                self.anchor_stack.push(anchor);
                self.stack.push(Node::Seq(Vec::new()));
            }
            Event::MappingStart(anchor, _) => {
                self.anchor_stack.push(anchor);
                self.stack.push(Node::Map(Vec::new(), None));
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let v = match self.stack.pop() {
                    Some(Node::Seq(i)) | Some(Node::Map(i, _)) => PhpValue::Array(i),
                    None => PhpValue::Null,
                };
                if let Some(a) = self.anchor_stack.pop().filter(|a| *a > 0) {
                    self.anchors.push((a, v.clone()));
                }
                self.push_value(v);
            }
            Event::Alias(id) => {
                let v = self.anchors.iter().rev().find(|(a, _)| *a == id).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                self.push_value(v);
            }
            _ => {}
        }
    }
}

/// Symfony Yaml Parser::parse($content) of the first document
pub fn symfony_parse(content: &str) -> Result<PhpValue, OrmError> {
    let mut b = Builder::default();
    Parser::new_from_str(content).load(&mut b, false).map_err(|e| OrmError::invalid_argument(e.to_string()))?;
    Ok(b.root.unwrap_or(PhpValue::Null))
}

impl YamlFixture {
    /// __construct($fixture): a string with a newline, or a path (relative to the base folder) that must exist
    pub fn new(fixture: &str, base_folder: &Path) -> Result<Self, OrmError> {
        if fixture.contains('\n') {
            return Ok(YamlFixture { fixture_file: None, fixture_string: Some(fixture.to_string()) });
        }
        let path = if Path::new(fixture).is_absolute() { PathBuf::from(fixture) } else { base_folder.join(fixture) };
        if !path.exists() {
            return Err(OrmError::invalid_argument(format!("YamlFixture::__construct(): Fixture path \"{}\" not found", path.display())));
        }
        Ok(YamlFixture { fixture_file: Some(path), fixture_string: None })
    }

    /// getFixtureFile()
    pub fn get_fixture_file(&self) -> Option<&Path> {
        self.fixture_file.as_deref()
    }

    /// getFixtureString()
    pub fn get_fixture_string(&self) -> Option<&str> {
        self.fixture_string.as_deref()
    }

    /// The parsed fixture (None: a missing file or no content)
    pub fn parse(&self) -> Result<Option<PhpValue>, OrmError> {
        let content = match (&self.fixture_string, &self.fixture_file) {
            (Some(s), _) => s.clone(),
            (None, Some(f)) if f.is_file() => std::fs::read_to_string(f).map_err(|e| OrmError::logic(e.to_string()))?,
            _ => return Ok(None),
        };
        let value = symfony_parse(&content)?;
        Ok(if value.truthy() { Some(value) } else { None })
    }

    /// writeInto(FixtureFactory $factory)
    pub fn write_into(&self, ds: &DataStore, factory: &mut FixtureFactory) -> Result<(), OrmError> {
        let Some(PhpValue::Array(content)) = self.parse()? else { return Ok(()) };
        for (class, items) in content {
            let class = match class {
                Key::Int(i) => i.to_string(),
                Key::Str(s) => s,
            };
            let PhpValue::Array(items) = items else { continue };
            for (identifier, data) in items {
                let identifier = match identifier {
                    Key::Int(i) => i.to_string(),
                    Key::Str(s) => s,
                };
                if ClassInfo::exists(&class) {
                    factory.create_object(ds, &class, &identifier, Some(data))?;
                } else {
                    factory.create_raw(ds, &class, &identifier, &data)?;
                }
            }
        }
        Ok(())
    }
}
