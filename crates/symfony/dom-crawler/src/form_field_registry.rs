//! `Symfony\Component\DomCrawler\FormFieldRegistry` – the fields of a form by name, nested by the
//! `name[a][b]` segments (an empty segment appends)

use regex::Regex;

use super::field::{FormField, SetValue};

/// A field, or the fields under a segment
#[derive(Clone, Debug)]
pub enum Entry {
    /// A field.
    Field(FormField),
    /// The entries under a name segment, in order.
    Map(Vec<(String, Entry)>),
}

/// `FormFieldRegistry`: the fields of a form by their nested names.
#[derive(Clone, Debug, Default)]
pub struct FormFieldRegistry {
    fields: Vec<(String, Entry)>,
}

/// `$target[]`: the next integer key
fn next_key(map: &[(String, Entry)]) -> String {
    map.iter().filter_map(|(k, _)| k.parse::<i64>().ok()).filter(|k| *k >= 0).max().map(|m| m + 1).unwrap_or(0).to_string()
}

impl FormFieldRegistry {
    /// An empty registry.
    pub fn new() -> FormFieldRegistry {
        FormFieldRegistry::default()
    }

    /// add($field)
    pub fn add(&mut self, field: FormField) {
        let segments = Self::get_segments(field.get_name());
        let mut target = &mut self.fields;
        let n = segments.len();
        for (i, path) in segments.into_iter().enumerate() {
            let key = if path.is_empty() { next_key(target) } else { path };
            let pos = match target.iter().position(|(k, _)| *k == key) {
                Some(p) => p,
                None => {
                    target.push((key, Entry::Map(vec![])));
                    target.len() - 1
                }
            };
            if i == n - 1 {
                target[pos].1 = Entry::Field(field);
                return;
            }
            if !matches!(target[pos].1, Entry::Map(_)) {
                target[pos].1 = Entry::Map(vec![]);
            }
            let Entry::Map(next) = &mut target[pos].1 else { unreachable!() };
            target = next;
        }
    }

    /// remove($name)
    pub fn remove(&mut self, name: &str) {
        let mut segments = Self::get_segments(name);
        let last = segments.pop().unwrap_or_default();
        let mut target = &mut self.fields;
        for path in segments {
            let Some(pos) = target.iter().position(|(k, _)| *k == path) else { return };
            let Entry::Map(next) = &mut target[pos].1 else { return };
            target = next;
        }
        target.retain(|(k, _)| *k != last);
    }

    /// get($name): the field or the fields under the name
    pub fn get(&self, name: &str) -> Result<&Entry, String> {
        let segments = Self::get_segments(name);
        let mut target: Option<&Entry> = None;
        let mut map = &self.fields;
        for path in segments {
            if target.is_some() && !matches!(target, Some(Entry::Map(_))) {
                return Err(format!("Unreachable field \"{path}\"."));
            }
            let Some((_, e)) = map.iter().find(|(k, _)| *k == path) else { return Err(format!("Unreachable field \"{path}\".")) };
            target = Some(e);
            if let Entry::Map(m) = e {
                map = m;
            }
        }
        target.ok_or_else(|| format!("Unreachable field \"{name}\"."))
    }

    /// get($name) of a single field, to change it
    pub fn get_mut(&mut self, name: &str) -> Result<&mut Entry, String> {
        let segments = Self::get_segments(name);
        let mut map = &mut self.fields;
        let n = segments.len();
        for (i, path) in segments.into_iter().enumerate() {
            let Some(pos) = map.iter().position(|(k, _)| *k == path) else { return Err(format!("Unreachable field \"{path}\".")) };
            if i == n - 1 {
                return Ok(&mut map[pos].1);
            }
            match &mut map[pos].1 {
                Entry::Map(m) => map = m,
                Entry::Field(_) => return Err(format!("Unreachable field \"{path}\".")),
            }
        }
        Err(format!("Unreachable field \"{name}\"."))
    }

    /// has($name)
    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_ok()
    }

    /// set($name, $value): a value of a field; an array sets the fields under the name
    pub fn set(&mut self, name: &str, value: SetValue) -> Result<(), String> {
        let target = self.get_mut(name)?;
        match target {
            Entry::Field(f) if !matches!(value, SetValue::List(_)) || matches!(f.kind, super::field::Kind::Choice(_)) => f.set_value(value),
            _ => match value {
                SetValue::List(l) => {
                    for (k, v) in l {
                        self.set(&format!("{name}[{k}]"), SetValue::Str(v))?;
                    }
                    Ok(())
                }
                _ => Err(format!("Cannot set value on a compound field \"{name}\".")),
            },
        }
    }

    /// all(): the fields by their full name
    pub fn all(&self) -> Vec<(String, &FormField)> {
        let mut out = vec![];
        Self::walk(&self.fields, "", &mut out);
        out
    }

    fn walk<'a>(array: &'a [(String, Entry)], base: &str, output: &mut Vec<(String, &'a FormField)>) {
        for (k, v) in array {
            let path = if base.is_empty() || base == "0" { k.clone() } else { format!("{base}[{k}]") };
            match v {
                Entry::Map(m) => Self::walk(m, &path, output),
                Entry::Field(f) => match output.iter_mut().find(|(p, _)| *p == path) {
                    Some(e) => e.1 = f,
                    None => output.push((path, f)),
                },
            }
        }
    }

    /// every field, to change them
    pub fn fields_mut(&mut self) -> Vec<&mut FormField> {
        fn walk<'a>(array: &'a mut [(String, Entry)], out: &mut Vec<&'a mut FormField>) {
            for (_, v) in array {
                match v {
                    Entry::Map(m) => walk(m, out),
                    Entry::Field(f) => out.push(f),
                }
            }
        }
        let mut out = vec![];
        walk(&mut self.fields, &mut out);
        out
    }

    /// getSegments($name): `foo[bar][]` → foo, bar, ''
    pub fn get_segments(name: &str) -> Vec<String> {
        let base = Regex::new(r"^(?P<base>[^\[]+)(?P<extra>(\[.*)|$)").unwrap();
        let seg = Regex::new(r"^\[(?P<segment>.*?)\](?P<extra>.*)$").unwrap();
        let Some(m) = base.captures(name) else { return vec![name.to_string()] };
        let mut segments = vec![m["base"].to_string()];
        let mut extra = m["extra"].to_string();
        while !extra.is_empty() && extra != "0" {
            match seg.captures(&extra) {
                Some(m) => {
                    segments.push(m["segment"].to_string());
                    extra = m["extra"].to_string();
                }
                None => {
                    segments.push(extra.clone());
                    break;
                }
            }
        }
        segments
    }
}
