//! The igbinary extension (3.2, format 2): `igbinary_serialize()` and `igbinary_unserialize()` as
//! converters from and to PHP's serialize() format, so that a caller with its own PHP values (which it
//! can serialize() and unserialize()) gets igbinary. The igbinary of a value is what igbinary_serialize()
//! gives for it after an unserialize(): strings (also array keys and class names) kept once and then
//! referred to by their number; every array, object and PHP reference numbered for the back references
//! (`r:` → objref, `R:` → the reference marker 0x25 and ref); a Serializable object's data verbatim;
//! numbers big-endian. Enums are not supported.

use std::collections::HashMap;

const NULL: u8 = 0x00;
const REF8: u8 = 0x01;
const REF16: u8 = 0x02;
const REF32: u8 = 0x03;
const FALSE: u8 = 0x04;
const TRUE: u8 = 0x05;
const LONG8P: u8 = 0x06;
const LONG8N: u8 = 0x07;
const LONG16P: u8 = 0x08;
const LONG16N: u8 = 0x09;
const LONG32P: u8 = 0x0a;
const LONG32N: u8 = 0x0b;
const DOUBLE: u8 = 0x0c;
const STRING_EMPTY: u8 = 0x0d;
const STRING_ID8: u8 = 0x0e;
const STRING_ID16: u8 = 0x0f;
const STRING_ID32: u8 = 0x10;
const STRING8: u8 = 0x11;
const STRING16: u8 = 0x12;
const STRING32: u8 = 0x13;
const ARRAY8: u8 = 0x14;
const ARRAY16: u8 = 0x15;
const ARRAY32: u8 = 0x16;
const OBJECT8: u8 = 0x17;
const OBJECT16: u8 = 0x18;
const OBJECT32: u8 = 0x19;
const OBJECT_ID8: u8 = 0x1a;
const OBJECT_ID16: u8 = 0x1b;
const OBJECT_ID32: u8 = 0x1c;
const OBJECT_SER8: u8 = 0x1d;
const OBJECT_SER16: u8 = 0x1e;
const OBJECT_SER32: u8 = 0x1f;
const LONG64P: u8 = 0x20;
const LONG64N: u8 = 0x21;
const OBJREF8: u8 = 0x22;
const OBJREF16: u8 = 0x23;
const OBJREF32: u8 = 0x24;
const REF: u8 = 0x25;
const STRING64: u8 = 0x26;

/// the header of format 2
const HEADER: [u8; 4] = [0, 0, 0, 2];

#[derive(Clone, Debug, PartialEq)]
enum Key {
    Int(i64),
    Str(Vec<u8>),
}

/// a value of the serialize() format, with its number (the `R:` / `r:` numbering)
#[derive(Clone, Debug, PartialEq)]
enum Node {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Vec<u8>),
    Array(Vec<(Key, Item)>),
    Object(Vec<u8>, Vec<(Key, Item)>),
    /// `C:` – a Serializable object's own data
    Custom(Vec<u8>, Vec<u8>),
    /// `r:n` – the object number n again
    ObjRef(usize),
    /// `R:n` – a PHP reference to the value number n
    Ref(usize),
}

#[derive(Clone, Debug, PartialEq)]
struct Item {
    slot: usize,
    node: Node,
}

/// the serialize() format
struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
    slot: usize,
}

impl Parser<'_> {
    fn err<T>(&self) -> Result<T, String> {
        Err(format!("Error at offset {} of {} bytes", self.pos, self.s.len()))
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        if self.s.get(self.pos) == Some(&c) {
            self.pos += 1;
            Ok(())
        } else {
            self.err()
        }
    }

    fn until(&mut self, end: u8) -> Result<&[u8], String> {
        let start = self.pos;
        while self.pos < self.s.len() && self.s[self.pos] != end {
            self.pos += 1;
        }
        if self.pos == self.s.len() {
            return self.err();
        }
        self.pos += 1;
        Ok(&self.s[start..self.pos - 1])
    }

    fn int_until(&mut self, end: u8) -> Result<i64, String> {
        let t = self.until(end)?;
        match std::str::from_utf8(t).ok().and_then(|t| t.parse().ok()) {
            Some(v) => Ok(v),
            None => self.err(),
        }
    }

    /// `len:"bytes"`
    fn quoted(&mut self) -> Result<Vec<u8>, String> {
        let len = self.int_until(b':')? as usize;
        self.expect(b'"')?;
        let Some(bytes) = self.s.get(self.pos..self.pos + len) else {
            return self.err();
        };
        let bytes = bytes.to_vec();
        self.pos += len;
        self.expect(b'"')?;
        Ok(bytes)
    }

    fn key(&mut self) -> Result<Key, String> {
        let t = self.s.get(self.pos).copied();
        self.pos += 2;
        match t {
            Some(b'i') => Ok(Key::Int(self.int_until(b';')?)),
            Some(b's') => {
                let k = self.quoted()?;
                self.expect(b';')?;
                Ok(Key::Str(k))
            }
            _ => self.err(),
        }
    }

    fn entries(&mut self) -> Result<Vec<(Key, Item)>, String> {
        let n = self.int_until(b':')?;
        self.expect(b'{')?;
        let mut out = vec![];
        for _ in 0..n {
            let k = self.key()?;
            out.push((k, self.item()?));
        }
        self.expect(b'}')?;
        Ok(out)
    }

    fn item(&mut self) -> Result<Item, String> {
        let t = self.s.get(self.pos).copied();
        // R: is not numbered
        if t != Some(b'R') {
            self.slot += 1;
        }
        let slot = self.slot;
        if t == Some(b'N') {
            self.pos += 1;
            self.expect(b';')?;
            return Ok(Item { slot, node: Node::Null });
        }
        self.pos += 1;
        self.expect(b':')?;
        let node = match t {
            Some(b'b') => Node::Bool(self.int_until(b';')? != 0),
            Some(b'i') => Node::Int(self.int_until(b';')?),
            Some(b'd') => {
                let t = self.until(b';')?;
                Node::Float(match t {
                    b"INF" => f64::INFINITY,
                    b"-INF" => f64::NEG_INFINITY,
                    b"NAN" => f64::NAN,
                    t => match std::str::from_utf8(t).ok().and_then(|t| t.parse().ok()) {
                        Some(f) => f,
                        None => return self.err(),
                    },
                })
            }
            Some(b's') => {
                let s = self.quoted()?;
                self.expect(b';')?;
                Node::Str(s)
            }
            Some(b'a') => Node::Array(self.entries()?),
            Some(b'O') => {
                let class = self.quoted()?;
                self.expect(b':')?;
                Node::Object(class, self.entries()?)
            }
            Some(b'C') => {
                let class = self.quoted()?;
                self.expect(b':')?;
                let len = self.int_until(b':')? as usize;
                self.expect(b'{')?;
                let Some(data) = self.s.get(self.pos..self.pos + len) else {
                    return self.err();
                };
                let data = data.to_vec();
                self.pos += len;
                self.expect(b'}')?;
                Node::Custom(class, data)
            }
            Some(b'r') => Node::ObjRef(self.int_until(b';')? as usize),
            Some(b'R') => Node::Ref(self.int_until(b';')? as usize),
            _ => return self.err(),
        };
        Ok(Item { slot, node })
    }
}

/// the referenced numbers (targets of `R:`)
fn referenced(item: &Item, out: &mut Vec<usize>) {
    match &item.node {
        Node::Ref(n) => out.push(*n),
        Node::Array(e) | Node::Object(_, e) => e.iter().for_each(|(_, i)| referenced(i, out)),
        _ => {}
    }
}

struct Encoder {
    out: Vec<u8>,
    strings: HashMap<Vec<u8>, u32>,
    /// the igbinary number of a value number
    ids: HashMap<usize, u32>,
    next_id: u32,
    refs: Vec<usize>,
    /// the value numbers of objects
    objects: Vec<usize>,
    /// the number of the first empty array: PHP's empty arrays are one shared array, so igbinary refers
    /// to it again
    empty_array: Option<u32>,
}

impl Encoder {
    fn sized(&mut self, len: u64, t8: u8, t16: u8, t32: u8) {
        if len <= 0xff {
            self.out.push(t8);
            self.out.push(len as u8);
        } else if len <= 0xffff {
            self.out.push(t16);
            self.out.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            self.out.push(t32);
            self.out.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }

    fn long(&mut self, v: i64) {
        let (neg, k) = if v >= 0 { (false, v as u64) } else { (true, (v as i128).unsigned_abs() as u64) };
        if k <= 0xff {
            self.out.push(if neg { LONG8N } else { LONG8P });
            self.out.push(k as u8);
        } else if k <= 0xffff {
            self.out.push(if neg { LONG16N } else { LONG16P });
            self.out.extend_from_slice(&(k as u16).to_be_bytes());
        } else if k <= 0xffff_ffff {
            self.out.push(if neg { LONG32N } else { LONG32P });
            self.out.extend_from_slice(&(k as u32).to_be_bytes());
        } else {
            self.out.push(if neg { LONG64N } else { LONG64P });
            self.out.extend_from_slice(&k.to_be_bytes());
        }
    }

    /// igbinary_serialize_string(): a string, or the number of the same string before
    fn string(&mut self, s: &[u8]) {
        if s.is_empty() {
            self.out.push(STRING_EMPTY);
            return;
        }
        if let Some(&id) = self.strings.get(s) {
            self.sized(id as u64, STRING_ID8, STRING_ID16, STRING_ID32);
            return;
        }
        self.strings.insert(s.to_vec(), self.strings.len() as u32);
        let len = s.len() as u64;
        if len > 0xffff_ffff {
            self.out.push(STRING64);
            self.out.extend_from_slice(&len.to_be_bytes());
        } else {
            self.sized(len, STRING8, STRING16, STRING32);
        }
        self.out.extend_from_slice(s);
    }

    /// the class name of an object: its name, or the number of the same string before
    fn class(&mut self, s: &[u8]) {
        if let Some(&id) = self.strings.get(s) {
            self.sized(id as u64, OBJECT_ID8, OBJECT_ID16, OBJECT_ID32);
            return;
        }
        self.strings.insert(s.to_vec(), self.strings.len() as u32);
        self.sized(s.len() as u64, OBJECT8, OBJECT16, OBJECT32);
        self.out.extend_from_slice(s);
    }

    fn entries(&mut self, e: &[(Key, Item)]) -> Result<(), String> {
        self.sized(e.len() as u64, ARRAY8, ARRAY16, ARRAY32);
        for (k, v) in e {
            match k {
                Key::Int(i) => self.long(*i),
                Key::Str(s) => self.string(s),
            }
            self.item(v)?;
        }
        Ok(())
    }

    fn number(&mut self, slot: usize) {
        self.ids.insert(slot, self.next_id);
        self.next_id += 1;
    }

    fn item(&mut self, item: &Item) -> Result<(), String> {
        let is_ref = self.refs.contains(&item.slot) && !matches!(item.node, Node::Ref(_));
        if is_ref {
            // the reference, numbered (an array or object in it shares the number)
            self.out.push(REF);
            self.number(item.slot);
        }
        match &item.node {
            Node::Null => self.out.push(NULL),
            Node::Bool(b) => self.out.push(if *b { TRUE } else { FALSE }),
            Node::Int(i) => self.long(*i),
            Node::Float(f) => {
                self.out.push(DOUBLE);
                self.out.extend_from_slice(&f.to_bits().to_be_bytes());
            }
            Node::Str(s) => self.string(s),
            Node::Array(e) if e.is_empty() && !is_ref => match self.empty_array {
                Some(id) => self.sized(id as u64, REF8, REF16, REF32),
                None => {
                    self.empty_array = Some(self.next_id);
                    self.number(item.slot);
                    self.entries(e)?;
                }
            },
            Node::Array(e) => {
                if !is_ref {
                    self.number(item.slot);
                }
                self.entries(e)?;
            }
            Node::Object(class, e) => {
                self.objects.push(item.slot);
                if !is_ref {
                    self.number(item.slot);
                }
                self.class(class);
                self.entries(e)?;
            }
            Node::Custom(class, data) => {
                self.objects.push(item.slot);
                if !is_ref {
                    self.number(item.slot);
                }
                self.class(class);
                self.sized(data.len() as u64, OBJECT_SER8, OBJECT_SER16, OBJECT_SER32);
                self.out.extend_from_slice(data);
            }
            Node::ObjRef(n) => {
                let id = *self.ids.get(n).ok_or("a back reference to an unknown object")?;
                self.sized(id as u64, OBJREF8, OBJREF16, OBJREF32);
            }
            Node::Ref(n) => {
                let id = *self.ids.get(n).ok_or("a reference to an unknown value")?;
                self.out.push(REF);
                // a reference to an object refers to the object
                if self.objects.contains(n) {
                    self.sized(id as u64, OBJREF8, OBJREF16, OBJREF32);
                } else {
                    self.sized(id as u64, REF8, REF16, REF32);
                }
            }
        }
        Ok(())
    }
}

/// igbinary_serialize() of the value `serialized` is the serialize() of
pub fn igbinary_serialize(serialized: &[u8]) -> Result<Vec<u8>, String> {
    let mut p = Parser { s: serialized, pos: 0, slot: 0 };
    let item = p.item()?;
    if p.pos != serialized.len() {
        return p.err();
    }
    let mut refs = vec![];
    referenced(&item, &mut refs);
    let mut e = Encoder { out: HEADER.to_vec(), strings: HashMap::new(), ids: HashMap::new(), next_id: 0, refs, objects: vec![], empty_array: None };
    e.item(&item)?;
    Ok(e.out)
}

struct Decoder<'a> {
    b: &'a [u8],
    pos: usize,
    strings: Vec<Vec<u8>>,
    /// the value number of every igbinary number, and where its serialize() starts in `out`
    slots: Vec<(usize, usize)>,
    slot: usize,
    out: Vec<u8>,
    /// the serialize() of an igbinary number read to its end (what a reference to it copies)
    done: HashMap<usize, Vec<u8>>,
}

/// the warning of a failed igbinary_unserialize() (its function and message)
fn fail<T>(function: &str, message: impl std::fmt::Display) -> Result<T, String> {
    Err(format!("igbinary_unserialize_{function}: {message}"))
}

impl Decoder<'_> {
    fn remaining(&self) -> usize {
        self.b.len() - self.pos
    }

    fn byte(&mut self, function: &str) -> Result<u8, String> {
        match self.b.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                Ok(b)
            }
            None => fail(function, "end-of-data"),
        }
    }

    fn uint(&mut self, n: usize, function: &str) -> Result<u64, String> {
        let Some(bytes) = self.b.get(self.pos..self.pos + n) else {
            return fail(function, "end-of-data");
        };
        self.pos += n;
        Ok(bytes.iter().fold(0u64, |a, &b| (a << 8) | b as u64))
    }

    fn bytes(&mut self, n: u64, function: &str) -> Result<Vec<u8>, String> {
        let Some(bytes) = usize::try_from(n).ok().and_then(|n| self.b.get(self.pos..self.pos.checked_add(n)?)) else {
            return fail(function, "end-of-data");
        };
        self.pos += bytes.len();
        Ok(bytes.to_vec())
    }

    fn long(&mut self, t: u8) -> Result<Option<i64>, String> {
        let (n, neg) = match t {
            LONG8P => (1, false),
            LONG8N => (1, true),
            LONG16P => (2, false),
            LONG16N => (2, true),
            LONG32P => (4, false),
            LONG32N => (4, true),
            LONG64P => (8, false),
            LONG64N => (8, true),
            _ => return Ok(None),
        };
        let k = self.uint(n, "long")?;
        // a 64 bit long out of range is 0 ("Too big 64bit long")
        Ok(Some(match neg {
            false if k > i64::MAX as u64 => 0,
            true if k > 1 << 63 => 0,
            true => (k as i64).wrapping_neg(),
            false => k as i64,
        }))
    }

    /// a string of type `t` (None: not a string type)
    fn string(&mut self, t: u8) -> Result<Option<Vec<u8>>, String> {
        let s = match t {
            STRING_EMPTY => return Ok(Some(vec![])),
            STRING_ID8 | STRING_ID16 | STRING_ID32 => {
                let id = self.uint(1 << (t - STRING_ID8), "string")? as usize;
                match self.strings.get(id) {
                    Some(s) => return Ok(Some(s.clone())),
                    None => return fail("string", "string index is out-of-bounds"),
                }
            }
            STRING8 | STRING16 | STRING32 | STRING64 => {
                let len = if t == STRING64 { self.uint(8, "chararray")? } else { self.uint(1 << (t - STRING8), "chararray")? };
                self.bytes(len, "chararray")?
            }
            _ => return Ok(None),
        };
        self.strings.push(s.clone());
        Ok(Some(s))
    }

    /// the number of a reference (`n` bytes), one of those read so far
    fn ref_id(&mut self, n: usize) -> Result<usize, String> {
        let id = self.uint(n, "ref")? as usize;
        if id >= self.slots.len() {
            return fail("ref", format!("invalid reference {id} >= {}", self.slots.len()));
        }
        Ok(id)
    }

    fn quoted(&mut self, s: &[u8]) {
        self.out.extend_from_slice(format!("{}:\"", s.len()).as_bytes());
        self.out.extend_from_slice(s);
        self.out.push(b'"');
    }

    /// the entries of an array (`function` "array") or of an object's properties, as PHP's array has
    /// them: a null key skipped, a key again replacing the value at its place
    fn entries(&mut self, t: u8, function: &str) -> Result<(), String> {
        let n = match t {
            ARRAY8 | ARRAY16 | ARRAY32 => self.uint(1 << (t - ARRAY8), function)?,
            _ => unreachable!(),
        };
        // a byte an entry at least
        if self.remaining() < n as usize {
            return fail(function, format!("data size {} smaller that requested array length {n}.", self.remaining()));
        }
        let start = self.out.len();
        // (key, where the entry starts and ends in `out`)
        let mut entries: Vec<(Vec<u8>, usize, usize)> = vec![];
        let mut replaced = false;
        for _ in 0..n {
            let kt = self.byte(function)?;
            let entry_start = self.out.len();
            if let Some(i) = self.long(kt)? {
                self.out.extend_from_slice(format!("i:{i};").as_bytes());
            } else if let Some(s) = self.string(kt)? {
                // (a numeric string stays a string key)
                self.out.extend_from_slice(b"s:");
                self.quoted(&s);
                self.out.push(b';');
            } else if kt == NULL {
                continue;
            } else {
                return fail(function, format!("unknown key type '{kt:02x}', position {}", self.pos));
            }
            let key = self.out[entry_start..].to_vec();
            self.value(false)?;
            match entries.iter().position(|(k, ..)| *k == key) {
                Some(i) => {
                    entries[i] = (key, entry_start, self.out.len());
                    replaced = true;
                }
                None => entries.push((key, entry_start, self.out.len())),
            }
        }
        let mut body = format!("{}:{{", entries.len()).into_bytes();
        if replaced {
            for (_, a, b) in &entries {
                body.extend_from_slice(&self.out[*a..*b]);
            }
        } else {
            body.extend_from_slice(&self.out[start..]);
        }
        body.push(b'}');
        self.out.truncate(start);
        self.out.extend_from_slice(&body);
        Ok(())
    }

    /// a value; `numbered` when its reference has its number already
    fn value(&mut self, numbered: bool) -> Result<(), String> {
        let t = self.byte("zval")?;
        // every value but R: gets a value number
        if t != REF {
            self.slot += 1;
        }
        match t {
            NULL => self.out.extend_from_slice(b"N;"),
            FALSE => self.out.extend_from_slice(b"b:0;"),
            TRUE => self.out.extend_from_slice(b"b:1;"),
            DOUBLE => {
                let f = f64::from_bits(self.uint(8, "double")?);
                self.out.extend_from_slice(format!("d:{};", php_double(f)).as_bytes());
            }
            ARRAY8 | ARRAY16 | ARRAY32 => {
                if !numbered {
                    self.slots.push((self.slot, self.out.len()));
                }
                let id = self.slots.len() - 1;
                let start = self.out.len();
                self.out.extend_from_slice(b"a:");
                self.entries(t, "array")?;
                self.done.insert(id, self.out[start..].to_vec());
            }
            // a reference that is not a PHP reference (the shared empty array): a copy of the value
            REF8 | REF16 | REF32 => {
                let id = self.ref_id(1 << (t - REF8))?;
                match self.done.get(&id) {
                    Some(copy) => {
                        let copy = copy.clone();
                        self.out.extend_from_slice(&copy);
                    }
                    // an array not read to its end yet
                    None => self.out.extend_from_slice(b"N;"),
                }
            }
            OBJECT8 | OBJECT16 | OBJECT32 | OBJECT_ID8 | OBJECT_ID16 | OBJECT_ID32 => {
                if !numbered {
                    self.slots.push((self.slot, self.out.len()));
                }
                let class = match t {
                    OBJECT8 | OBJECT16 | OBJECT32 => {
                        let len = self.uint(1 << (t - OBJECT8), "chararray")?;
                        let c = self.bytes(len, "chararray")?;
                        self.strings.push(c.clone());
                        c
                    }
                    _ => {
                        let id = self.uint(1 << (t - OBJECT_ID8), "string")? as usize;
                        match self.strings.get(id) {
                            Some(c) => c.clone(),
                            None => return fail("string", "string index is out-of-bounds"),
                        }
                    }
                };
                let next = self.byte("object")?;
                match next {
                    OBJECT_SER8 | OBJECT_SER16 | OBJECT_SER32 => {
                        let len = self.uint(1 << (next - OBJECT_SER8), "object_ser")?;
                        let data = self.bytes(len, "object_ser")?;
                        self.out.extend_from_slice(b"C:");
                        self.quoted(&class);
                        self.out.extend_from_slice(format!(":{}:{{", data.len()).as_bytes());
                        self.out.extend_from_slice(&data);
                        self.out.push(b'}');
                    }
                    ARRAY8 | ARRAY16 | ARRAY32 => {
                        self.out.extend_from_slice(b"O:");
                        self.quoted(&class);
                        self.out.push(b':');
                        self.entries(next, "object_properties")?;
                    }
                    _ => return fail("object", format!("unknown object inner type '{next:02x}', position {}", self.pos)),
                }
            }
            OBJREF8 | OBJREF16 | OBJREF32 => {
                let id = self.ref_id(1 << (t - OBJREF8))?;
                let slot = self.slots[id].0;
                self.out.extend_from_slice(format!("r:{slot};").as_bytes());
            }
            REF => {
                let next = *self.b.get(self.pos).ok_or("igbinary_unserialize_zval: end-of-data")?;
                if matches!(next, REF8 | REF16 | REF32 | OBJREF8 | OBJREF16 | OBJREF32) {
                    self.pos += 1;
                    let n = if next >= OBJREF8 { next - OBJREF8 } else { next - REF8 };
                    let id = self.ref_id(1 << n)?;
                    let slot = self.slots[id].0;
                    self.out.extend_from_slice(format!("R:{slot};").as_bytes());
                } else {
                    // the reference: numbered with the value number its value gets
                    self.slots.push((self.slot + 1, self.out.len()));
                    let id = self.slots.len() - 1;
                    let start = self.out.len();
                    self.value(true)?;
                    self.done.insert(id, self.out[start..].to_vec());
                }
            }
            t => {
                if let Some(i) = self.long(t)? {
                    self.out.extend_from_slice(format!("i:{i};").as_bytes());
                } else if let Some(s) = self.string(t)? {
                    self.out.extend_from_slice(b"s:");
                    self.quoted(&s);
                    self.out.push(b';');
                } else {
                    return fail("zval", format!("unknown type '{t:02x}', position {}", self.pos));
                }
            }
        }
        Ok(())
    }
}

/// igbinary_unserialize($data), given as the serialize() of the value; Err is the warning of its null
pub fn igbinary_unserialize(data: &[u8]) -> Result<Vec<u8>, String> {
    // "": false, without a warning
    if data.is_empty() {
        return Ok(b"b:0;".to_vec());
    }
    if data.len() < 5 {
        return fail("header", format!("expected at least 5 bytes of data, got {} byte(s)", data.len()));
    }
    let version = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    if version != 1 && version != 2 {
        let endianness = if version & 0x00ff_ffff == 0 && version != 0 { " (wrong endianness?)" } else { "" };
        return fail("header", format!("unsupported version: {version}, should be 1 or 2{endianness}"));
    }
    let mut d = Decoder { b: data, pos: 4, strings: vec![], slots: vec![], slot: 0, out: vec![], done: HashMap::new() };
    d.value(false)?;
    if d.remaining() > 0 {
        return Err("igbinary_unserialize: received more data to unserialize than expected".into());
    }
    Ok(d.out)
}

/// a double as serialize() writes it (serialize_precision -1): the shortest digits that read back,
/// exponential below 1.0E-4 and from 1.0E+15 on… as php_gcvt() with 17 digits
pub fn php_double(f: f64) -> String {
    if f.is_nan() {
        return "NAN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "INF".into() } else { "-INF".into() };
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    // the shortest digits and the exponent of the first one
    let e = format!("{:e}", f.abs());
    let (mantissa, exp) = e.split_once('e').unwrap();
    let mut digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let exp: i32 = exp.parse().unwrap();
    // a value halfway between two shortest candidates: zend_dtoa() rounds half to even (Rust's up)
    let n = digits.len();
    let exact = format!("{:.800e}", f.abs());
    let (exact_m, exact_e) = exact.split_once('e').unwrap();
    let exact_digits: Vec<u8> = exact_m.bytes().filter(|c| *c != b'.').collect();
    if exact_e.parse::<i32>() == Ok(exp) && exact_digits.get(n) == Some(&b'5') && exact_digits[n + 1..].iter().all(|c| *c == b'0') && (exact_digits[n - 1] - b'0') % 2 == 0 {
        digits = String::from_utf8_lossy(&exact_digits[..n]).into_owned();
    }
    let decpt = exp + 1;
    let sign = if f < 0.0 { "-" } else { "" };
    if decpt < -3 || decpt > 17 {
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        return format!("{sign}{}.{rest}E{}{}", &digits[..1], if exp < 0 { "-" } else { "+" }, exp.abs());
    }
    if decpt <= 0 {
        return format!("{sign}0.{}{digits}", "0".repeat((-decpt) as usize));
    }
    let decpt = decpt as usize;
    if digits.len() <= decpt {
        format!("{sign}{digits}{}", "0".repeat(decpt - digits.len()))
    } else {
        format!("{sign}{}.{}", &digits[..decpt], &digits[decpt..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn known() {
        // from PHP 8.5 with igbinary 3.2.15
        let cases = [
            ("a:3:{i:0;s:3:\"Foo\";i:1;s:3:\"Foo\";s:1:\"a\";s:3:\"Foo\";}", "00000002140306001103466f6f06010e001101610e00"),
            ("O:3:\"Foo\":3:{s:1:\"a\";i:1;s:4:\"\0*\0b\";s:1:\"x\";s:6:\"\0Foo\0c\";s:3:\"Foo\";}", "000000021703466f6f140311016106011104002a0062110178110600466f6f00630e00"),
            ("a:2:{i:0;O:8:\"stdClass\":1:{s:1:\"x\";s:3:\"Foo\";}i:1;r:2;}", "00000002140206001708737464436c61737314011101781103466f6f06012201"),
            ("C:3:\"Old\":3:{raw}", "0000000217034f6c641d03726177"),
            ("a:2:{i:0;a:1:{i:0;i:1;}i:1;R:2;}", "0000000214020600251401060006010601250101"),
            ("a:4:{i:0;a:1:{i:0;i:1;}i:1;R:2;i:2;O:8:\"stdClass\":0:{}i:3;r:4;}", "000000021404060025140106000601060125010106021708737464436c617373140006032202"),
            ("d:0.1;", "000000020c3fb999999999999a"),
        ];
        for (ser, ig) in cases {
            assert_eq!(igbinary_serialize(ser.as_bytes()).unwrap(), hex(ig), "{ser}");
            assert_eq!(String::from_utf8_lossy(&igbinary_unserialize(&hex(ig)).unwrap()), ser);
        }
    }

    #[test]
    fn doubles() {
        for (f, s) in [(1e14, "100000000000000"), (1e16, "10000000000000000"), (12345678901234567.0, "12345678901234568"), (0.0001, "0.0001"), (0.00001, "1.0E-5"), (-0.0, "-0"), (1.5e300, "1.5E+300"), (5e-324, "5.0E-324"), (1.0 / 3.0, "0.3333333333333333"), (-1e20, "-1.0E+20"), (1.25e-7, "1.25E-7")] {
            assert_eq!(php_double(f), s, "{f}");
        }
    }
}
