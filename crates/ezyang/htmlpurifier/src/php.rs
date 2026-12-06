//! PHP runtime pieces the port relies on: ordered arrays with PHP key semantics, the mixed values of
//! configuration directives, `ctype_*`, `trim()` with a character list, `htmlspecialchars()`, numeric
//! string handling, `trigger_error()` and exceptions.
//!
//! This module is not a PHP class; it stands in for the parts of the PHP language HTML Purifier uses.

use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// A PHP array key: integer, or a string that is not a canonical decimal integer.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Key {
    /// integer key
    I(i64),
    /// string key
    S(String),
}

impl Key {
    /// The key PHP uses for the string `s` ("12" becomes the integer 12, "012" stays a string).
    pub fn from_str(s: &str) -> Key {
        match canonical_int(s) {
            Some(i) => Key::I(i),
            None => Key::S(s.to_string()),
        }
    }
    /// The key as PHP converts it to a string.
    pub fn as_string(&self) -> String {
        match self {
            Key::I(i) => i.to_string(),
            Key::S(s) => s.clone(),
        }
    }
    /// Is this an integer key?
    pub fn is_int(&self) -> bool {
        matches!(self, Key::I(_))
    }
}

impl From<&str> for Key {
    fn from(s: &str) -> Key {
        Key::from_str(s)
    }
}
impl From<&String> for Key {
    fn from(s: &String) -> Key {
        Key::from_str(s)
    }
}
impl From<String> for Key {
    fn from(s: String) -> Key {
        match canonical_int(&s) {
            Some(i) => Key::I(i),
            None => Key::S(s),
        }
    }
}
impl From<i64> for Key {
    fn from(i: i64) -> Key {
        Key::I(i)
    }
}
impl From<usize> for Key {
    fn from(i: usize) -> Key {
        Key::I(i as i64)
    }
}
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::I(i) => write!(f, "{i}"),
            Key::S(s) => f.write_str(s),
        }
    }
}

/// The integer PHP turns a string array key into, if it is a canonical decimal integer.
fn canonical_int(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 20 {
        return None;
    }
    let digits = if b[0] == b'-' { &b[1..] } else { b };
    if digits.is_empty() || !digits.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if digits[0] == b'0' && (digits.len() > 1 || b[0] == b'-') {
        return None;
    }
    s.parse::<i64>().ok()
}

/// An ordered PHP array (hash map that keeps insertion order).
#[derive(Clone, Debug, PartialEq)]
pub struct PArray<V> {
    items: Vec<(Key, V)>,
    next: i64,
}

impl<V> Default for PArray<V> {
    fn default() -> Self {
        PArray { items: Vec::new(), next: 0 }
    }
}

impl<V> PArray<V> {
    /// `array()`
    pub fn new() -> Self {
        PArray { items: Vec::new(), next: 0 }
    }
    /// `count()`
    pub fn len(&self) -> usize {
        self.items.len()
    }
    /// `empty()` for an array
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    fn pos(&self, k: &Key) -> Option<usize> {
        self.items.iter().position(|(e, _)| e == k)
    }
    /// `$a[$k]` (None when unset)
    pub fn get(&self, k: &Key) -> Option<&V> {
        self.items.iter().find(|(e, _)| e == k).map(|(_, v)| v)
    }
    /// `$a[$k]` for a mutable access
    pub fn get_mut(&mut self, k: &Key) -> Option<&mut V> {
        self.items.iter_mut().find(|(e, _)| e == k).map(|(_, v)| v)
    }
    /// `$a['name']`
    pub fn get_s(&self, k: &str) -> Option<&V> {
        self.get(&Key::from_str(k))
    }
    /// `array_key_exists($k, $a)`
    pub fn has(&self, k: &Key) -> bool {
        self.pos(k).is_some()
    }
    /// `array_key_exists('name', $a)`
    pub fn has_s(&self, k: &str) -> bool {
        self.has(&Key::from_str(k))
    }
    /// `$a[$k] = $v`
    pub fn set(&mut self, k: impl Into<Key>, v: V) {
        let k = k.into();
        if let Key::I(i) = k {
            if i >= self.next {
                self.next = i.saturating_add(1);
            }
        }
        match self.pos(&k) {
            Some(p) => self.items[p].1 = v,
            None => self.items.push((k, v)),
        }
    }
    /// `$a[] = $v`
    pub fn push(&mut self, v: V) {
        let k = self.next;
        self.next += 1;
        self.items.push((Key::I(k), v));
    }
    /// `unset($a[$k])`
    pub fn remove(&mut self, k: &Key) -> Option<V> {
        self.pos(k).map(|p| self.items.remove(p).1)
    }
    /// `unset($a['name'])`
    pub fn remove_s(&mut self, k: &str) -> Option<V> {
        self.remove(&Key::from_str(k))
    }
    /// `foreach ($a as $k => $v)`
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&Key, &V)> {
        self.items.iter().map(|(k, v)| (k, v))
    }
    /// `foreach ($a as $k => &$v)`
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&Key, &mut V)> {
        self.items.iter_mut().map(|(k, v)| (&*k, v))
    }
    /// `array_keys()`
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &Key> {
        self.items.iter().map(|(k, _)| k)
    }
    /// `array_values()` as an iterator
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.items.iter().map(|(_, v)| v)
    }
    /// consumes the array into its pairs
    pub fn into_pairs(self) -> Vec<(Key, V)> {
        self.items
    }
    /// `array_pop()`
    pub fn pop(&mut self) -> Option<(Key, V)> {
        let r = self.items.pop();
        // PHP resets the next free index after array_pop
        self.next = self.items.iter().filter_map(|(k, _)| if let Key::I(i) = k { Some(*i + 1) } else { None }).max().unwrap_or(0).max(0);
        r
    }
    /// the first pair (`reset()`)
    pub fn first(&self) -> Option<(&Key, &V)> {
        self.items.first().map(|(k, v)| (k, v))
    }
    /// the last pair (`end()`)
    pub fn last(&self) -> Option<(&Key, &V)> {
        self.items.last().map(|(k, v)| (k, v))
    }
    /// keeps the pairs `f` accepts
    pub fn retain(&mut self, mut f: impl FnMut(&Key, &V) -> bool) {
        self.items.retain(|(k, v)| f(k, v));
    }
    /// `ksort()` with the default flags (PHP 8 comparison of keys)
    pub fn ksort(&mut self) {
        self.items.sort_by(|(a, _), (b, _)| compare_keys(a, b));
    }
}

impl<V: Clone> PArray<V> {
    /// builds an array from pairs, as successive `$a[$k] = $v`
    pub fn from_pairs<K: Into<Key>>(pairs: impl IntoIterator<Item = (K, V)>) -> Self {
        let mut a = PArray::new();
        for (k, v) in pairs {
            a.set(k, v);
        }
        a
    }
    /// builds a list (`array($a, $b, ...)`)
    pub fn from_list(values: impl IntoIterator<Item = V>) -> Self {
        let mut a = PArray::new();
        for v in values {
            a.push(v);
        }
        a
    }
    /// `array_merge($this, $other)`: integer keys are renumbered, string keys overwrite
    pub fn merge(&self, other: &PArray<V>) -> PArray<V> {
        let mut out = PArray::new();
        for (k, v) in self.items.iter().chain(other.items.iter()) {
            match k {
                Key::I(_) => out.push(v.clone()),
                Key::S(_) => out.set(k.clone(), v.clone()),
            }
        }
        out
    }
    /// `$this + $other`: keys of `other` not in `self` are appended
    pub fn plus(&self, other: &PArray<V>) -> PArray<V> {
        let mut out = self.clone();
        for (k, v) in other.items.iter() {
            if !out.has(k) {
                out.set(k.clone(), v.clone());
            }
        }
        out
    }
    /// `array_values()`
    pub fn values_list(&self) -> PArray<V> {
        PArray::from_list(self.items.iter().map(|(_, v)| v.clone()))
    }
    /// `array_reverse($a)` (string keys kept, integer keys renumbered)
    pub fn reversed(&self) -> PArray<V> {
        let mut out = PArray::new();
        for (k, v) in self.items.iter().rev() {
            match k {
                Key::I(_) => out.push(v.clone()),
                Key::S(_) => out.set(k.clone(), v.clone()),
            }
        }
        out
    }
}

/// PHP 8 key ordering for `ksort()`: integers numerically, numeric/non-numeric strings as PHP 8 compares them.
pub fn compare_keys(a: &Key, b: &Key) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Key::I(x), Key::I(y)) => x.cmp(y),
        (Key::S(x), Key::S(y)) => compare_strings_smart(x, y),
        (Key::I(x), Key::S(y)) => {
            if is_numeric(y) {
                (*x as f64).partial_cmp(&to_float(y)).unwrap_or(Ordering::Equal)
            } else {
                x.to_string().as_str().cmp(y.as_str())
            }
        }
        (Key::S(_), Key::I(_)) => compare_keys(b, a).reverse(),
    }
}

/// PHP 8 `$a <=> $b` for two strings: numerically when both are numeric, bytewise otherwise.
pub fn compare_strings_smart(a: &str, b: &str) -> std::cmp::Ordering {
    if is_numeric(a) && is_numeric(b) {
        to_float(a).partial_cmp(&to_float(b)).unwrap_or(std::cmp::Ordering::Equal)
    } else {
        a.as_bytes().cmp(b.as_bytes())
    }
}

impl PArray<bool> {
    /// a lookup table `array($a => true, ...)`
    pub fn lookup<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> Self {
        let mut a = PArray::new();
        for n in names {
            a.set(Key::from_str(n.as_ref()), true);
        }
        a
    }
    /// `isset($lookup[$name])`
    pub fn isset(&self, name: &str) -> bool {
        self.has_s(name)
    }
}

/// A PHP object stored in a configuration value (lexer, filter or injector instance).
#[derive(Clone)]
pub struct Object(pub Rc<dyn Any>);

impl fmt::Debug for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("object")
    }
}
impl PartialEq for Object {
    fn eq(&self, other: &Object) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// A mixed PHP value as configuration directives hold it.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    /// null
    #[default]
    Null,
    /// bool
    Bool(bool),
    /// int
    Int(i64),
    /// float
    Float(f64),
    /// string
    Str(String),
    /// array
    Arr(PArray<Value>),
    /// object
    Obj(Object),
}

impl Value {
    /// `'text'`
    pub fn s(s: &str) -> Value {
        Value::Str(s.to_string())
    }
    /// `is_null()`
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
    /// PHP truthiness (`(bool)$v`)
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !(s.is_empty() || s == "0"),
            Value::Arr(a) => !a.is_empty(),
            Value::Obj(_) => true,
        }
    }
    /// the string, if this is one
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    /// the array, if this is one
    pub fn as_arr(&self) -> Option<&PArray<Value>> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }
    /// `(string)$v` for scalars
    pub fn to_php_string(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(true) => "1".into(),
            Value::Bool(false) => String::new(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => float_to_string(*f),
            Value::Str(s) => s.clone(),
            Value::Arr(_) => "Array".into(),
            Value::Obj(_) => "Object".into(),
        }
    }
    /// a lookup (`array(key => true)`) as a set of keys; empty for non-arrays
    pub fn lookup(&self) -> PArray<bool> {
        let mut out = PArray::new();
        if let Value::Arr(a) = self {
            for (k, v) in a.iter() {
                out.set(k.clone(), v.truthy());
            }
        }
        out
    }
    /// `gettype()`
    pub fn gettype(&self) -> &'static str {
        match self {
            Value::Null => "NULL",
            Value::Bool(_) => "boolean",
            Value::Int(_) => "integer",
            Value::Float(_) => "double",
            Value::Str(_) => "string",
            Value::Arr(_) => "array",
            Value::Obj(_) => "object",
        }
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Str(s.to_string())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::Str(s)
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}
impl From<i64> for Value {
    fn from(i: i64) -> Value {
        Value::Int(i)
    }
}
impl From<PArray<Value>> for Value {
    fn from(a: PArray<Value>) -> Value {
        Value::Arr(a)
    }
}

/// PHP's float to string conversion (precision 17 shortest round-trip, as `(string)$f` in PHP 8)
pub fn float_to_string(f: f64) -> String {
    if f.is_nan() {
        return "NAN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "INF".into() } else { "-INF".into() };
    }
    if f == f.trunc() && f.abs() < 1e15 {
        let s = format!("{}", f as i64);
        return if f == 0.0 && f.is_sign_negative() { "-0".into() } else { s };
    }
    let s = format!("{f:?}");
    // Rust uses e.g. "1e21"; PHP writes "1.0E+21"
    if let Some(p) = s.find('e') {
        let (m, e) = s.split_at(p);
        let e = &e[1..];
        let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
        let e = if let Some(stripped) = e.strip_prefix('-') { format!("-{stripped}") } else { format!("+{e}") };
        return format!("{m}E{e}");
    }
    s
}

// --- ctype ------------------------------------------------------------------------------------

/// `ctype_lower()`
pub fn ctype_lower(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_lowercase())
}
/// `ctype_upper()`
pub fn ctype_upper(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_uppercase())
}
/// `ctype_alpha()`
pub fn ctype_alpha(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphabetic())
}
/// `ctype_digit()` for a string
pub fn ctype_digit(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}
/// `ctype_xdigit()`
pub fn ctype_xdigit(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_hexdigit())
}
/// `ctype_alnum()`
pub fn ctype_alnum(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric())
}
/// is the byte one of the C locale `isspace()` characters (space, \t, \n, \v, \f, \r)?
pub fn is_space_byte(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}
/// `ctype_space()`
pub fn ctype_space(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(is_space_byte)
}

// --- strings ----------------------------------------------------------------------------------

/// `strtolower()` (ASCII only, as in PHP 8.2+)
pub fn strtolower(s: &str) -> String {
    s.to_ascii_lowercase()
}
/// `strtoupper()`
pub fn strtoupper(s: &str) -> String {
    s.to_ascii_uppercase()
}

/// expands a PHP trim character list (with `a..z` ranges) into a byte mask
fn char_mask(chars: &str) -> [bool; 256] {
    let mut mask = [false; 256];
    let b = chars.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if i + 3 < b.len() && b[i + 1] == b'.' && b[i + 2] == b'.' && b[i + 3] >= b[i] {
            for c in b[i]..=b[i + 3] {
                mask[c as usize] = true;
            }
            i += 4;
        } else {
            mask[b[i] as usize] = true;
            i += 1;
        }
    }
    mask
}

/// PHP's default trim characters
pub const TRIM_DEFAULT: &str = " \t\n\r\0\x0B";

/// `trim($s, $chars)`
pub fn trim_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    let mask = char_mask(chars);
    let b = s.as_bytes();
    let mut start = 0;
    let mut end = b.len();
    while start < end && mask[b[start] as usize] {
        start += 1;
    }
    while end > start && mask[b[end - 1] as usize] {
        end -= 1;
    }
    // the mask only holds ASCII when used by HTML Purifier, so these are char boundaries
    substr_bytes(s, start, end)
}
/// `ltrim($s, $chars)`
pub fn ltrim_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    let mask = char_mask(chars);
    let b = s.as_bytes();
    let mut start = 0;
    while start < b.len() && mask[b[start] as usize] {
        start += 1;
    }
    substr_bytes(s, start, b.len())
}
/// `rtrim($s, $chars)`
pub fn rtrim_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    let mask = char_mask(chars);
    let b = s.as_bytes();
    let mut end = b.len();
    while end > 0 && mask[b[end - 1] as usize] {
        end -= 1;
    }
    substr_bytes(s, 0, end)
}
/// `trim($s)`
pub fn trim(s: &str) -> &str {
    trim_chars(s, TRIM_DEFAULT)
}
/// `rtrim($s)`
pub fn rtrim(s: &str) -> &str {
    rtrim_chars(s, TRIM_DEFAULT)
}
/// `ltrim($s)`
pub fn ltrim(s: &str) -> &str {
    ltrim_chars(s, TRIM_DEFAULT)
}

/// a byte range of `s`; when the range cuts a UTF-8 sequence the bytes are kept as they are
pub fn substr_bytes(s: &str, start: usize, end: usize) -> &str {
    let end = end.min(s.len());
    let start = start.min(end);
    match s.get(start..end) {
        Some(x) => x,
        // SAFETY-free fallback: HTML Purifier strings are UTF-8 at this point; a cut in the middle of a
        // character can only come from byte arithmetic PHP does as well, keep the bytes
        None => unsafe { std::str::from_utf8_unchecked(&s.as_bytes()[start..end]) },
    }
}

/// `substr($s, $start, $length)` with PHP's negative offsets/lengths
pub fn substr(s: &str, start: i64, length: Option<i64>) -> &str {
    let len = s.len() as i64;
    let mut st = if start < 0 { (len + start).max(0) } else { start };
    if st > len {
        st = len;
    }
    let en = match length {
        None => len,
        Some(l) if l < 0 => (len + l).max(st),
        Some(l) => (st + l).min(len),
    };
    substr_bytes(s, st as usize, en.max(st) as usize)
}

/// `strpos()` (byte offset)
pub fn strpos(h: &str, n: &str, offset: usize) -> Option<usize> {
    if offset > h.len() {
        return None;
    }
    find_bytes(&h.as_bytes()[offset..], n.as_bytes()).map(|p| p + offset)
}
/// `strrpos()`
pub fn strrpos(h: &str, n: &str) -> Option<usize> {
    let hb = h.as_bytes();
    let nb = n.as_bytes();
    if nb.len() > hb.len() {
        return None;
    }
    (0..=hb.len() - nb.len()).rev().find(|&i| &hb[i..i + nb.len()] == nb)
}
/// byte search
pub fn find_bytes(h: &[u8], n: &[u8]) -> Option<usize> {
    if n.is_empty() {
        return Some(0);
    }
    if n.len() > h.len() {
        return None;
    }
    h.windows(n.len()).position(|w| w == n)
}
/// `substr_count()`
pub fn substr_count(h: &str, n: &str) -> usize {
    if n.is_empty() {
        return 0;
    }
    let hb = h.as_bytes();
    let nb = n.as_bytes();
    let mut c = 0;
    let mut i = 0;
    while i + nb.len() <= hb.len() {
        if &hb[i..i + nb.len()] == nb {
            c += 1;
            i += nb.len();
        } else {
            i += 1;
        }
    }
    c
}
/// `strspn($s, $mask, $start)`
pub fn strspn(s: &str, mask: &str, start: usize) -> usize {
    let m = mask.as_bytes();
    s.as_bytes().iter().skip(start).take_while(|c| m.contains(c)).count()
}
/// `strcspn($s, $mask, $start)`
pub fn strcspn(s: &str, mask: &str, start: usize) -> usize {
    let m = mask.as_bytes();
    s.as_bytes().iter().skip(start).take_while(|c| !m.contains(c)).count()
}
/// `strtr($s, $pairs)`: longest match first, each position replaced once
pub fn strtr(s: &str, pairs: &[(&str, &str)]) -> String {
    let pairs: Vec<(&[u8], &[u8])> = pairs.iter().filter(|(k, _)| !k.is_empty()).map(|(k, v)| (k.as_bytes(), v.as_bytes())).collect();
    if pairs.is_empty() {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    'outer: while i < b.len() {
        let mut best: Option<(usize, &[u8])> = None;
        for (k, v) in &pairs {
            if b[i..].starts_with(k) && best.is_none_or(|(l, _)| k.len() > l) {
                best = Some((k.len(), v));
            }
        }
        if let Some((l, v)) = best {
            out.extend_from_slice(v);
            i += l;
            continue 'outer;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| unsafe { String::from_utf8_unchecked(e.into_bytes()) })
}
/// `str_replace($search, $replace, $s)` for one pair
pub fn str_replace(search: &str, replace: &str, s: &str) -> String {
    if search.is_empty() {
        return s.to_string();
    }
    s.replace(search, replace)
}
/// `ucfirst()`
pub fn ucfirst(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) if f.is_ascii() => f.to_ascii_uppercase().to_string() + c.as_str(),
        Some(f) => f.to_string() + c.as_str(),
        None => String::new(),
    }
}
/// the byte at `i` as PHP's `$s[$i]` (empty past the end)
pub fn byte_at(s: &str, i: usize) -> Option<u8> {
    s.as_bytes().get(i).copied()
}

/// htmlspecialchars() quote flags
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quotes {
    /// ENT_NOQUOTES
    No,
    /// ENT_COMPAT: double quotes only
    Compat,
    /// ENT_QUOTES: both (single quote as `&#039;`)
    Both,
}

/// `htmlspecialchars($s, $flags, 'UTF-8')` (double_encode true, no ENT_SUBSTITUTE: invalid UTF-8 gives '')
pub fn htmlspecialchars(s: &str, q: Quotes) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if q != Quotes::No => out.push_str("&quot;"),
            '\'' if q == Quotes::Both => out.push_str("&#039;"),
            c => out.push(c),
        }
    }
    out
}
/// `htmlspecialchars()` over bytes that may not be valid UTF-8 (returns '' then, like PHP)
pub fn htmlspecialchars_bytes(s: &[u8], q: Quotes) -> String {
    match std::str::from_utf8(s) {
        Ok(s) => htmlspecialchars(s, q),
        Err(_) => String::new(),
    }
}

// --- numbers ----------------------------------------------------------------------------------

/// `is_numeric()` for a string (PHP 8: leading whitespace and trailing whitespace allowed)
pub fn is_numeric(s: &str) -> bool {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let t = t.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let b = t.as_bytes();
    if b.is_empty() {
        return false;
    }
    let mut i = 0;
    if b[i] == b'+' || b[i] == b'-' {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - ds;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let fs = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - fs;
    }
    if int_digits == 0 && frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let es = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j == es {
            return false;
        }
        i = j;
    }
    i == b.len()
}

/// the longest numeric prefix of `s` as PHP reads it for `(int)` / `(float)` casts
fn numeric_prefix(s: &str) -> (&str, bool) {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut is_float = false;
    let int_end = i;
    let mut has_digits = i > ds;
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > i + 1 || has_digits {
            has_digits = has_digits || j > i + 1;
            is_float = true;
            i = j;
        }
    }
    if has_digits && i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let es = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > es {
            is_float = true;
            i = j;
        }
    }
    if !has_digits {
        return ("", false);
    }
    if !is_float {
        return (&t[..int_end], false);
    }
    (&t[..i], true)
}

/// `(int)$s`
pub fn to_int(s: &str) -> i64 {
    let (p, is_float) = numeric_prefix(s);
    if p.is_empty() {
        return 0;
    }
    if is_float {
        return float_to_int(p.parse::<f64>().unwrap_or(0.0));
    }
    match p.parse::<i64>() {
        Ok(i) => i,
        Err(_) => {
            // integer overflow: PHP reads it as a float and converts (saturating on 64-bit since PHP 8? no: wraps
            // through the float, which is out of range → since PHP 7 on 64-bit platforms the result is
            // PHP_INT_MAX/MIN for numeric strings)
            if p.starts_with('-') { i64::MIN } else { i64::MAX }
        }
    }
}
/// `(int)$f` (PHP 8 on 64-bit: out-of-range and NaN give 0 since PHP 7? — modular arithmetic as in PHP ≥ 7)
pub fn float_to_int(f: f64) -> i64 {
    if !f.is_finite() {
        return 0;
    }
    if f >= -9.223_372_036_854_776e18 && f < 9.223_372_036_854_776e18 {
        return f as i64;
    }
    // zend_dval_to_lval_cap is not used for casts; PHP 8 returns the modular result
    let m = f.rem_euclid(18_446_744_073_709_551_616.0);
    let u = m as u64;
    u as i64
}
/// `(float)$s`
pub fn to_float(s: &str) -> f64 {
    let (p, _) = numeric_prefix(s);
    if p.is_empty() {
        return 0.0;
    }
    p.parse::<f64>().unwrap_or(0.0)
}
/// `hexdec()` (non-hex characters ignored; float when it overflows)
pub fn hexdec(s: &str) -> f64 {
    let mut v: f64 = 0.0;
    for c in s.bytes() {
        if let Some(d) = (c as char).to_digit(16) {
            v = v * 16.0 + d as f64;
        }
    }
    v
}

/// PHP 8 `$a <=> $b` for an int and a string (the numeric string is compared as a number, any
/// other string compares with the int's decimal form bytewise)
pub fn compare_int_str(a: i64, b: &str) -> std::cmp::Ordering {
    if is_numeric(b) {
        (a as f64).partial_cmp(&to_float(b)).unwrap_or(std::cmp::Ordering::Equal)
    } else {
        a.to_string().as_bytes().cmp(b.as_bytes())
    }
}

/// A scalar operand of `min()`/`max()` as HTML Purifier mixes them (an int bound and a string)
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    /// int
    I(i64),
    /// string
    S(String),
}

impl Scalar {
    fn cmp_php(&self, other: &Scalar) -> std::cmp::Ordering {
        match (self, other) {
            (Scalar::I(a), Scalar::I(b)) => a.cmp(b),
            (Scalar::I(a), Scalar::S(b)) => compare_int_str(*a, b),
            (Scalar::S(a), Scalar::I(b)) => compare_int_str(*b, a).reverse(),
            (Scalar::S(a), Scalar::S(b)) => compare_strings_smart(a, b),
        }
    }
    /// `min($a, $b)` (the first one when they compare equal)
    pub fn min(a: Scalar, b: Scalar) -> Scalar {
        if b.cmp_php(&a) == std::cmp::Ordering::Less { b } else { a }
    }
    /// `max($a, $b)` (the first one when they compare equal)
    pub fn max(a: Scalar, b: Scalar) -> Scalar {
        if b.cmp_php(&a) == std::cmp::Ordering::Greater { b } else { a }
    }
    /// `(int)$v`
    pub fn to_int(&self) -> i64 {
        match self {
            Scalar::I(i) => *i,
            Scalar::S(s) => to_int(s),
        }
    }
    /// `(float)$v`
    pub fn to_float(&self) -> f64 {
        match self {
            Scalar::I(i) => *i as f64,
            Scalar::S(s) => to_float(s),
        }
    }
}

/// PCRE's `\s` without the UTF-8 flag: space, \t, \n, \v, \f, \r
pub fn is_pcre_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// `preg_split('/\s+/', $s)`
pub fn split_pcre_space(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        if is_pcre_space(b[i]) {
            out.push(substr_bytes(s, start, i).to_string());
            while i < b.len() && is_pcre_space(b[i]) {
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }
    out.push(substr_bytes(s, start, b.len()).to_string());
    out
}

/// `str_repeat($s, $n)` (empty for n <= 0)
pub fn str_repeat(s: &str, n: i64) -> String {
    if n <= 0 { String::new() } else { s.repeat(n as usize) }
}

/// Translates a delimited PCRE pattern (`/.../imsx`) into a regex for the `fancy_regex` engine, which
/// handles lookarounds and backreferences; `$` keeps PCRE's meaning (end, or before a final newline)
/// unless the D modifier is given. Returns None when the pattern cannot be used.
pub fn pcre_to_regex(pattern: &str) -> Option<fancy_regex::Regex> {
    let b = pattern.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= b.len() {
        return None;
    }
    let open = b[i];
    if open.is_ascii_alphanumeric() || open == b'\\' {
        return None;
    }
    let close = match open {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        b'<' => b'>',
        c => c,
    };
    let body_start = i + 1;
    let end = pattern.rfind(close as char)?;
    if end < body_start {
        return None;
    }
    let body = &pattern[body_start..end];
    let mods = &pattern[end + 1..];
    let mut flags = String::new();
    let mut dollar_end_only = false;
    for m in mods.chars() {
        match m {
            'i' | 'm' | 's' | 'x' => flags.push(m),
            'u' => {}
            'D' => dollar_end_only = true,
            '\n' | ' ' | '\r' => {}
            _ => return None,
        }
    }
    let multiline = flags.contains('m');
    let mut out = String::new();
    if !flags.is_empty() {
        out.push_str(&format!("(?{flags})"));
    }
    // rewrite unescaped `$` outside classes, and the PCRE escapes that mean ASCII classes
    let cs: Vec<char> = body.chars().collect();
    let mut k = 0;
    let mut in_class = false;
    while k < cs.len() {
        let c = cs[k];
        if c == '\\' && k + 1 < cs.len() {
            let n = cs[k + 1];
            match n {
                'd' => out.push_str(if in_class { "0-9" } else { "[0-9]" }),
                'D' => out.push_str("[^0-9]"),
                's' => out.push_str(if in_class { "\\t\\n\\x0B\\x0C\\r " } else { "[\\t\\n\\x0B\\x0C\\r ]" }),
                'S' => out.push_str("[^\\t\\n\\x0B\\x0C\\r ]"),
                'w' => out.push_str(if in_class { "A-Za-z0-9_" } else { "[A-Za-z0-9_]" }),
                'W' => out.push_str("[^A-Za-z0-9_]"),
                c2 if c2 == close as char => out.push(c2),
                _ => {
                    out.push(c);
                    out.push(n);
                }
            }
            k += 2;
            continue;
        }
        if in_class {
            if c == ']' {
                in_class = false;
            }
            out.push(c);
        } else if c == '[' {
            in_class = true;
            out.push(c);
            if k + 1 < cs.len() && cs[k + 1] == '^' {
                out.push('^');
                k += 1;
            }
            if k + 1 < cs.len() && cs[k + 1] == ']' {
                out.push_str("\\]");
                k += 1;
            }
        } else if c == '$' && !multiline && !dollar_end_only {
            out.push_str("(?=\\n?\\z)");
        } else {
            out.push(c);
        }
        k += 1;
    }
    fancy_regex::Regex::new(&out).ok()
}

/// `preg_match($pattern, $subject)` for a user-supplied delimited pattern (false when it is invalid)
pub fn preg_match(pattern: &str, subject: &str) -> bool {
    match pcre_to_regex(pattern) {
        Some(r) => r.is_match(subject).unwrap_or(false),
        None => {
            trigger_error("preg_match(): Compilation failed", Level::Warning);
            false
        }
    }
}

/// `rawurldecode()` (bytes: the result need not be UTF-8)
pub fn rawurldecode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            let h = |c: u8| (c as char).to_digit(16).unwrap() as u8;
            out.push(h(b[i + 1]) * 16 + h(b[i + 2]));
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// `rawurlencode()`
pub fn rawurlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'~') {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `base64_encode()`
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

/// `base64_decode()` in non-strict mode: characters outside the alphabet are skipped, padding ends the data
pub fn base64_decode(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &c in s {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// PHP 8 `$a == $b` for two strings (numerically when both are numeric)
pub fn loose_eq_str(a: &str, b: &str) -> bool {
    if is_numeric(a) && is_numeric(b) {
        to_float(a) == to_float(b)
    } else {
        a == b
    }
}

/// `hash_hmac('sha256', $data, $key)`
pub fn hash_hmac_sha256(data: &str, key: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut k = key.as_bytes().to_vec();
    if k.len() > 64 {
        k = Sha256::digest(&k).to_vec();
    }
    k.resize(64, 0);
    let ipad: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(data.as_bytes());
    let ih = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(ih);
    outer.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// --- errors -----------------------------------------------------------------------------------

/// PHP error levels used by `trigger_error()` and the error collector
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    /// E_ERROR (1)
    Error = 1,
    /// E_WARNING (2)
    Warning = 2,
    /// E_NOTICE (8)
    Notice = 8,
    /// E_USER_ERROR (256)
    UserError = 256,
    /// E_USER_WARNING (512)
    UserWarning = 512,
    /// E_USER_NOTICE (1024)
    UserNotice = 1024,
    /// E_USER_DEPRECATED (16384)
    UserDeprecated = 16384,
}

thread_local! {
    static TRIGGERED: RefCell<Vec<(Level, String)>> = const { RefCell::new(Vec::new()) };
}

/// `trigger_error($msg, $level)`: recorded so callers can read them with [`take_triggered_errors`]
pub fn trigger_error(msg: impl Into<String>, level: Level) {
    TRIGGERED.with(|t| t.borrow_mut().push((level, msg.into())));
}
/// the errors triggered since the last call
pub fn take_triggered_errors() -> Vec<(Level, String)> {
    TRIGGERED.with(|t| std::mem::take(&mut *t.borrow_mut()))
}

/// A thrown PHP exception (`Exception`, `HTMLPurifier_Exception`, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct Exception {
    /// the PHP class name
    pub class: &'static str,
    /// the message
    pub message: String,
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.class, self.message)
    }
}

/// `throw new $class($msg)`: unwinds to the nearest [`catch`]
pub fn throw(class: &'static str, msg: impl Into<String>) -> ! {
    install_quiet_hook();
    std::panic::panic_any(Exception { class, message: msg.into() })
}

fn install_quiet_hook() {
    use std::sync::Once;
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if info.payload().downcast_ref::<Exception>().is_none() {
                prev(info);
            }
        }));
    });
}

/// `try { f() } catch (Exception $e)`: an [`Exception`] thrown by `f` becomes `Err`; other panics propagate
pub fn catch<T>(f: impl FnOnce() -> T) -> Result<T, Exception> {
    install_quiet_hook();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => Ok(v),
        Err(p) => match p.downcast::<Exception>() {
            Ok(e) => Err(*e),
            Err(p) => std::panic::resume_unwind(p),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_arrays() {
        assert_eq!(Key::from_str("12"), Key::I(12));
        assert_eq!(Key::from_str("012"), Key::S("012".into()));
        assert_eq!(Key::from_str("-0"), Key::S("-0".into()));
        let mut a: PArray<i32> = PArray::new();
        a.set("x", 1);
        a.push(2);
        a.set("5", 3);
        a.push(4);
        assert_eq!(a.keys().cloned().collect::<Vec<_>>(), vec![Key::S("x".into()), Key::I(0), Key::I(5), Key::I(6)]);
        let m = a.merge(&PArray::from_pairs([("x", 9)]));
        assert_eq!(m.get_s("x"), Some(&9));
        assert_eq!(m.get(&Key::I(2)), Some(&4));
    }

    #[test]
    fn strings_and_numbers() {
        assert_eq!(trim_chars("--a-b--", "-"), "a-b");
        assert_eq!(trim_chars("Ab9:-._x!", "A..Za..z0..9:-._"), "!");
        assert_eq!(strtr("&amp;&lt;", &[("&amp;", "&"), ("&lt;", "<")]), "&<");
        assert!(is_numeric(" 1.5e3"));
        assert!(is_numeric("1. "));
        assert!(!is_numeric("1e"));
        assert!(!is_numeric("."));
        assert_eq!(to_int("12abc"), 12);
        assert_eq!(to_int("1e3"), 1000);
        assert_eq!(to_int("-3.9"), -3);
        assert_eq!(float_to_string(0.5), "0.5");
        assert_eq!(float_to_string(3.0), "3");
        assert_eq!(htmlspecialchars("<a href=\"x\">'", Quotes::Compat), "&lt;a href=&quot;x&quot;&gt;'");
    }

    #[test]
    fn exceptions() {
        let r: Result<(), Exception> = catch(|| throw("HTMLPurifier_Exception", "boom"));
        assert_eq!(r.unwrap_err().message, "boom");
    }
}
