//! GridState (framework/src/Forms/GridField/GridState.php) and GridState_Data
//! (GridState_Data.php) – the state of a GridField that travels in the `<name>[GridState]`
//! hidden field and the `gridState-<name>-<n>` request variable.

use crate::json::Json;

/// One value of GridState_Data: a nested GridState_Data or a plain value
#[derive(Clone, Debug)]
pub enum StateValue {
    /// A nested `GridState_Data`.
    Data(GridStateData),
    /// A plain value.
    Val(Json),
}

/// GridState_Data: ordered values plus the defaults set by initDefaults()
#[derive(Clone, Debug, Default)]
pub struct GridStateData {
    data: Vec<(String, StateValue)>,
    defaults: Vec<(String, Json)>,
}

impl GridStateData {
    /// `$data->$name` (`__get`): the nested GridState_Data, created when missing
    pub fn child(&mut self, name: &str) -> &mut GridStateData {
        let i = match self.data.iter().position(|(k, _)| k == name) {
            Some(i) => i,
            None => {
                self.data.push((name.to_string(), StateValue::Data(GridStateData::default())));
                self.data.len() - 1
            }
        };
        let slot = &mut self.data[i].1;
        // getData(): an array value becomes a GridState_Data
        if let StateValue::Val(v) = slot {
            if matches!(v, Json::Map(_) | Json::List(_) | Json::EmptyObject) {
                let mut d = GridStateData::default();
                d.merge(v);
                *slot = StateValue::Data(d);
            }
        }
        match slot {
            StateValue::Data(d) => d,
            // a scalar where an object is expected: PHP would fail too; replace it
            StateValue::Val(_) => {
                *slot = StateValue::Data(GridStateData::default());
                match slot {
                    StateValue::Data(d) => d,
                    StateValue::Val(_) => unreachable!(),
                }
            }
        }
    }

    /// `$data->$name` of a plain value (`null` when missing)
    pub fn get(&self, name: &str) -> Option<&Json> {
        self.data.iter().find(|(k, _)| k == name).and_then(|(_, v)| match v {
            StateValue::Val(j) => Some(j),
            StateValue::Data(_) => None,
        })
    }

    /// Whether `$name` is a GridState_Data with values (toArray() not empty)
    pub fn child_array(&self, name: &str) -> Vec<(String, Json)> {
        match self.data.iter().find(|(k, _)| k == name).map(|(_, v)| v) {
            Some(StateValue::Data(d)) => d.to_array(),
            Some(StateValue::Val(Json::Map(m))) => m.clone(),
            _ => vec![],
        }
    }

    /// `$data->$name = $value` (`__set`)
    pub fn set(&mut self, name: &str, value: Json) {
        match self.data.iter_mut().find(|(k, _)| k == name) {
            Some(e) => e.1 = StateValue::Val(value),
            None => self.data.push((name.to_string(), StateValue::Val(value))),
        }
    }

    /// initDefaults()
    pub fn init_defaults(&mut self, defaults: &[(&str, Json)]) {
        for (k, v) in defaults {
            match self.defaults.iter_mut().find(|(dk, _)| dk == k) {
                Some(e) => e.1 = v.clone(),
                None => self.defaults.push((k.to_string(), v.clone())),
            }
            if !self.data.iter().any(|(dk, _)| dk == k) {
                self.data.push((k.to_string(), StateValue::Val(v.clone())));
            }
        }
    }

    /// GridState::mergeValues()
    fn merge(&mut self, v: &Json) {
        let entries: Vec<(String, Json)> = match v {
            Json::Map(m) => m.clone(),
            Json::List(l) => l.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
            _ => vec![],
        };
        for (k, v) in entries {
            match v {
                Json::Map(_) | Json::List(_) | Json::EmptyObject => self.child(&k).merge(&v),
                v => self.set(&k, v),
            }
        }
    }

    /// toArray()
    pub fn to_array(&self) -> Vec<(String, Json)> {
        self.data
            .iter()
            .map(|(k, v)| {
                let j = match v {
                    StateValue::Data(d) => Json::Map(d.to_array()),
                    StateValue::Val(j) => j.clone(),
                };
                (k.clone(), j)
            })
            .collect()
    }

    /// getChangesArray()
    pub fn changes_array(&self) -> Vec<(String, Json)> {
        let mut out = vec![];
        for (k, v) in &self.data {
            match v {
                StateValue::Data(d) => {
                    let c = d.changes_array();
                    if c.is_empty() {
                        continue;
                    }
                    out.push((k.clone(), Json::Map(c)));
                }
                StateValue::Val(j) => {
                    if self.defaults.iter().any(|(dk, dv)| dk == k && strict_eq(dv, j)) {
                        continue;
                    }
                    out.push((k.clone(), j.clone()));
                }
            }
        }
        out
    }
}

/// PHP `===`
fn strict_eq(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Map(x), Json::Map(y)) => x.len() == y.len() && x.iter().zip(y).all(|((ka, va), (kb, vb))| ka == kb && strict_eq(va, vb)),
        (Json::Map(x), Json::EmptyObject) | (Json::EmptyObject, Json::Map(x)) => x.is_empty(),
        (Json::List(x), Json::Map(y)) | (Json::Map(y), Json::List(x)) => x.is_empty() && y.is_empty(),
        (Json::List(x), Json::EmptyObject) | (Json::EmptyObject, Json::List(x)) => x.is_empty(),
        _ => a == b,
    }
}

/// GridState: the hidden field holding the GridState_Data
#[derive(Clone, Debug, Default)]
pub struct GridState {
    /// The state's data (`getData()`).
    pub data: GridStateData,
}

impl GridState {
    /// GridState::setValue(): merge a JSON value into the data
    pub fn set_value(&mut self, value: &str) {
        if let Some(j) = parse_json(value) {
            if matches!(j, Json::Map(_) | Json::List(_)) && !is_empty(&j) {
                self.data.merge(&j);
            }
        }
    }

    /// GridState::getValue(): json_encode(getChangesArray(), JSON_FORCE_OBJECT)
    pub fn value(&self) -> String {
        let mut out = String::new();
        write_force_object(&Json::Map(self.data.changes_array()), &mut out);
        out
    }
}

fn is_empty(j: &Json) -> bool {
    match j {
        Json::Map(m) => m.is_empty(),
        Json::List(l) => l.is_empty(),
        _ => false,
    }
}

/// json_encode(.., JSON_FORCE_OBJECT): every array is an object
fn write_force_object(j: &Json, out: &mut String) {
    match j {
        Json::Map(m) => {
            out.push('{');
            for (i, (k, v)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Json::Str(k.clone()).encode());
                out.push(':');
                write_force_object(v, out);
            }
            out.push('}');
        }
        Json::List(l) => {
            let m: Vec<(String, Json)> = l.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect();
            write_force_object(&Json::Map(m), out);
        }
        Json::EmptyObject => out.push_str("{}"),
        other => out.push_str(&other.encode()),
    }
}

/// json_decode($s, true) keeping the key order
pub fn parse_json(s: &str) -> Option<Json> {
    let mut p = Parser { b: s.as_bytes(), i: 0 };
    let v = p.value()?;
    p.ws();
    (p.i == p.b.len()).then_some(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.b.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Option<Json> {
        self.ws();
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut m = vec![];
                if self.eat(b'}') {
                    return Some(Json::Map(m));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    let v = self.value()?;
                    match m.iter_mut().find(|(ek, _): &&mut (String, Json)| *ek == k) {
                        Some(e) => e.1 = v,
                        None => m.push((k, v)),
                    }
                    if self.eat(b',') {
                        continue;
                    }
                    if self.eat(b'}') {
                        return Some(Json::Map(m));
                    }
                    return None;
                }
            }
            b'[' => {
                self.i += 1;
                let mut l = vec![];
                if self.eat(b']') {
                    return Some(Json::List(l));
                }
                loop {
                    l.push(self.value()?);
                    if self.eat(b',') {
                        continue;
                    }
                    if self.eat(b']') {
                        return Some(Json::List(l));
                    }
                    return None;
                }
            }
            b'"' => self.string().map(Json::Str),
            b't' => self.lit("true", Json::Bool(true)),
            b'f' => self.lit("false", Json::Bool(false)),
            b'n' => self.lit("null", Json::Null),
            _ => self.number(),
        }
    }

    fn lit(&mut self, s: &str, v: Json) -> Option<Json> {
        if self.b[self.i..].starts_with(s.as_bytes()) {
            self.i += s.len();
            Some(v)
        } else {
            None
        }
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.i;
        while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        if s.is_empty() {
            return None;
        }
        match s.parse::<i64>() {
            Ok(i) => Some(Json::Int(i)),
            Err(_) => s.parse::<f64>().ok().map(Json::Float),
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out: Vec<u8> = vec![];
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            self.i += 4;
                            let mut cp = u32::from_str_radix(hex, 16).ok()?;
                            if (0xD800..0xDC00).contains(&cp) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                let lo = u32::from_str_radix(std::str::from_utf8(self.b.get(self.i + 2..self.i + 6)?).ok()?, 16).ok()?;
                                self.i += 6;
                                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                            }
                            let ch = char::from_u32(cp)?;
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                c => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_not_serialized() {
        let mut s = GridState::default();
        s.data.set("Readonly", Json::Bool(true));
        s.data.child("GridFieldPaginator").init_defaults(&[("currentPage", Json::Int(1)), ("itemsPerPage", Json::Int(30))]);
        assert_eq!(s.value(), r#"{"Readonly":true}"#);
        s.set_value(r#"{"GridFieldPaginator":{"currentPage":2}}"#);
        assert_eq!(s.value(), r#"{"Readonly":true,"GridFieldPaginator":{"currentPage":2}}"#);
    }
}
