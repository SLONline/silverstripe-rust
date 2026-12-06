//! `SilverStripe\TemplateEngine\ScopeManager` – the scope stack (items, overlays, `$Up`/`$Top`, iterator variables,
//! underlay and globals) of one template render.
//!
//! PHP's compiled template drives the ScopeManager through locally() / scopeToIntermediateValue() / pushScope() /
//! next() / popScope() and one of getOutputValue(), getValueAsArgument() or hasValue() at the end of a lookup. The
//! node tree here is evaluated with the same calls, a lookup at a time.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::basic_iterator_support::BasicIteratorSupport;
use crate::ss_template_parser::{Arg, CmpOp, Expr, Lookup};

/// One scope of the item stack: the item and, inside a loop, its iterator position
pub struct Frame {
    /// The item of the scope.
    pub item: Value,
    /// (index, total) when inside a loop
    pub iter: Option<(usize, usize)>,
}

/// ScopeManager: scope stack of one template render
pub struct ScopeManager<'r, 'a> {
    /// The render context (globals, underlay, Requirements).
    pub r: &'r Renderer<'a>,
    /// The scope stack; the last frame is the current scope.
    pub frames: RefCell<Vec<Frame>>,
    /// The overlays (`$overlay` of the render and of includes), looked up before the item of the template's own scope.
    pub overlay: RefCell<Vec<Rc<HashMap<String, Value>>>>,
    /// the engine rendering (its partial cache store)
    pub(crate) engine: &'r crate::SSTemplateEngine,
}

impl<'r, 'a> ScopeManager<'r, 'a> {
    /// `__construct($item, $overlay, $underlay, $inheritedScope)` – the underlay lives on the Renderer
    pub fn new(r: &'r Renderer<'a>, engine: &'r crate::SSTemplateEngine, item: Value, overlay: HashMap<String, Value>) -> Self {
        ScopeManager { r, frames: RefCell::new(vec![Frame { item, iter: None }]), overlay: RefCell::new(vec![Rc::new(overlay)]), engine }
    }

    /// getCurrentItem(): the item of the current scope (the current element of a loop)
    pub fn get_current_item(&self) -> Value {
        self.current_item()
    }

    /// The item of the current scope (`Value::Null` with no scope).
    pub fn current_item(&self) -> Value {
        self.frames.borrow().last().map(|f| f.item.clone()).unwrap_or(Value::Null)
    }

    /// locally(): a lookup starts at the current scope (every lookup here does)
    pub fn locally(&self) -> &Self {
        self
    }

    /// self(): the current item
    pub fn self_(&self) -> Value {
        self.current_item()
    }

    /// pushScope() with the item of the scope (`<% with %>`, a loop element)
    pub fn push_scope(&self, item: Value, iter: Option<(usize, usize)>) {
        self.frames.borrow_mut().push(Frame { item, iter });
    }

    /// popScope()
    pub fn pop_scope(&self) {
        self.frames.borrow_mut().pop();
    }

    /// next() of a loop: the elements of the item of the lookup (BadMethodCallException is raised for a ModelData
    /// that names its class looped by a lookup – a bare `<% loop %>` goes on with the scope's own iterator; other values that are not iterable loop once, null and empty values not at all)
    pub fn next_items(&self, v: &Value, of_lookup: bool) -> Vec<Value> {
        match v {
            Value::List(l) => l.as_ref().clone(),
            Value::Obj(o) if o.items().is_some() => o.items().unwrap_or_default(),
            // a ModelData that says its class (ArrayData) and is no list: ViewLayerData::getIterator() throws
            Value::Obj(o) if of_lookup && o.exists() && o.class_name().is_some() => {
                self.r.throw("BadMethodCallException", &format!("{} is not iterable.", o.class_name().unwrap_or_default()));
                vec![]
            }
            Value::Null => vec![],
            other if other.truthy() => vec![other.clone()],
            _ => vec![],
        }
    }

    /// scopeToIntermediateValue() along a lookup, then getValueAsArgument() of its last step
    pub fn get_value_as_argument(&self, lk: &Lookup) -> Value {
        self.eval_lookup(lk)
    }

    /// getOutputValue(): the lookup as template output
    pub fn get_output_value(&self, lk: &Lookup) -> String {
        self.eval_lookup(lk).output(self.r)
    }

    /// hasValue(): whether the lookup has a value (ModelData::hasValue() / exists())
    pub fn has_value(&self, lk: &Lookup) -> bool {
        self.eval_lookup(lk).truthy()
    }

    /// The value of an argument (a literal, or a lookup's getValueAsArgument())
    pub fn eval_arg(&self, a: &Arg) -> Value {
        match a {
            Arg::Null => Value::Null,
            Arg::Bool(b) => Value::Bool(*b),
            Arg::Str(s) => Value::text(s.as_str()),
            Arg::Num(n) => match php_number(n) {
                PV::Int(i) => Value::Int(i),
                PV::Float(f) => Value::text(php_float_to_string(f)),
                _ => Value::Null,
            },
            Arg::Lookup(lk) | Arg::Default(_, lk) => self.eval_lookup(lk),
        }
    }

    /// An argument converted to a PHP string (a lookup gives its getOutputValue())
    pub fn arg_output(&self, a: &Arg) -> String {
        match a {
            Arg::Lookup(lk) | Arg::Default(_, lk) => self.get_output_value(lk),
            a => php_value(self, a).to_php_string(),
        }
    }

    /// Evaluates a lookup from the current scope, step by step, to its value.
    pub fn eval_lookup(&self, lk: &Lookup) -> Value {
        let nframes = self.frames.borrow().len();
        let mut frame_idx = nframes.saturating_sub(1);
        let mut cur: Option<Value> = None;
        for (i, step) in lk.steps.iter().enumerate() {
            let args: Vec<Value> = step.args.as_ref().map(|a| a.iter().map(|x| self.eval_arg(x)).collect()).unwrap_or_default();
            if i == 0 {
                match step.name.as_str() {
                    "up" => {
                        frame_idx = frame_idx.saturating_sub(1);
                        cur = Some(self.frames.borrow()[frame_idx].item.clone());
                        continue;
                    }
                    "top" => {
                        frame_idx = 0;
                        cur = Some(self.frames.borrow()[0].item.clone());
                        continue;
                    }
                    _ => {}
                }
                cur = Some(self.lookup_in_scope_as(frame_idx, &step.name, Some(&step.orig), &args).unwrap_or(Value::Null));
            } else {
                let base = cur.take().unwrap_or(Value::Null);
                if step.name == "up" {
                    frame_idx = frame_idx.saturating_sub(1);
                    cur = Some(self.frames.borrow()[frame_idx].item.clone());
                    continue;
                }
                // a chain continuing from $Up / $Top uses the full scope lookup on that frame
                let from_scope = matches!(lk.steps[i - 1].name.as_str(), "up" | "top");
                cur = Some(if from_scope {
                    self.lookup_in_scope_as(frame_idx, &step.name, Some(&step.orig), &args).unwrap_or(Value::Null)
                } else {
                    base.call_as(&step.name, &step.orig, &args, self.r).unwrap_or(Value::Null)
                });
            }
        }
        cur.unwrap_or(Value::Null)
    }

    /// getObj(): overlay -> item -> underlay (lazy sub-templates, iterator properties, globals)
    /// The overlay belongs to the template's own scope: a loop or with block pushes a scope without it
    /// (pushScope() clears the overlay; `$Up` / `$Top` back to it restore it)
    pub fn lookup_in_scope(&self, frame_idx: usize, name: &str, args: &[Value]) -> Option<Value> {
        self.lookup_in_scope_as(frame_idx, name, None, args)
    }

    /// lookup_in_scope() of a template step: `orig` is the name as the template writes it (fields of the item
    /// are looked up case-sensitively where PHP does)
    pub fn lookup_in_scope_as(&self, frame_idx: usize, name: &str, orig: Option<&str>, args: &[Value]) -> Option<Value> {
        if let Some(ov) = self.overlay.borrow().last().filter(|_| frame_idx == 0) {
            if let Some(v) = ov.get(name) {
                return Some(v.clone());
            }
        }
        let (item, iter) = {
            let frames = self.frames.borrow();
            let f = &frames[frame_idx];
            (f.item.clone(), f.iter)
        };
        let v = match orig {
            Some(orig) => item.call_as(name, orig, args, self.r),
            None => item.call(name, args, self.r),
        };
        if let Some(v) = v {
            return Some(v);
        }
        let lazy = self.r.underlay.borrow().get(name).cloned();
        if let Some(f) = lazy {
            // a sub-template has no underlay of its own
            let saved = std::mem::take(&mut *self.r.underlay.borrow_mut());
            let v = f(self.r);
            *self.r.underlay.borrow_mut() = saved;
            return Some(v);
        }
        let (pos, total) = iter.unwrap_or((0, 1));
        if let Some(v) = BasicIteratorSupport::new(pos, total).call(name, args, self.r) {
            return Some(v);
        }
        self.r.globals.global(name, args, self.r)
            .or_else(|| framework::view::generic_template_global_provider::GenericTemplateGlobalProvider::global(name, args, self.r))
    }

    /// An `if` condition as the compiled PHP evaluates it
    pub fn eval_expr(&self, e: &Expr) -> bool {
        match e {
            Expr::Or(a, b) => self.eval_expr(a) || self.eval_expr(b),
            Expr::And(a, b) => self.eval_expr(a) && self.eval_expr(b),
            Expr::Not(a) => !self.eval_expr(a),
            // PresenceCheck: hasValue() of a lookup, `(bool)` of a literal
            Expr::Present(Arg::Lookup(lk) | Arg::Default(_, lk)) => self.has_value(lk),
            Expr::Present(a) => php_value(self, a).truthy(),
            Expr::Cmp(a, op, b) => {
                let (va, vb) = (php_value(self, a), php_value(self, b));
                match op {
                    CmpOp::Eq => php_cmp(&va, &vb) == Some(Ordering::Equal),
                    CmpOp::Ne => php_cmp(&va, &vb) != Some(Ordering::Equal),
                    CmpOp::Lt => php_cmp(&va, &vb) == Some(Ordering::Less),
                    CmpOp::Gt => php_cmp(&va, &vb) == Some(Ordering::Greater),
                    CmpOp::Le => matches!(php_cmp(&va, &vb), Some(Ordering::Less | Ordering::Equal)),
                    CmpOp::Ge => matches!(php_cmp(&va, &vb), Some(Ordering::Greater | Ordering::Equal)),
                }
            }
        }
    }
}

/// A PHP value of the compiled template (a literal or a getOutputValue() string)
#[derive(Debug, Clone, PartialEq)]
pub enum PV {
    /// `null`.
    Null,
    /// A bool.
    Bool(bool),
    /// An int.
    Int(i64),
    /// A float.
    Float(f64),
    /// A string.
    Str(String),
}

impl PV {
    /// `(bool)`
    pub fn truthy(&self) -> bool {
        match self {
            PV::Null => false,
            PV::Bool(b) => *b,
            PV::Int(i) => *i != 0,
            PV::Float(f) => *f != 0.0,
            PV::Str(s) => !(s.is_empty() || s == "0"),
        }
    }

    /// `(string)`
    pub fn to_php_string(&self) -> String {
        match self {
            PV::Null | PV::Bool(false) => String::new(),
            PV::Bool(true) => "1".into(),
            PV::Int(i) => i.to_string(),
            PV::Float(f) => php_float_to_string(*f),
            PV::Str(s) => s.clone(),
        }
    }
}

/// The PHP value of an argument in a comparison: a lookup is its getOutputValue()
fn php_value(s: &ScopeManager, a: &Arg) -> PV {
    match a {
        Arg::Null => PV::Null,
        Arg::Bool(b) => PV::Bool(*b),
        Arg::Str(t) => PV::Str(t.clone()),
        Arg::Num(n) => php_number(n),
        Arg::Lookup(lk) | Arg::Default(_, lk) => PV::Str(s.get_output_value(lk)),
    }
}

/// The value of an IntegerOrFloat literal as PHP reads it (`0x1A`, `0b10`, `010` octal, `1.5`, `1e3`, sign)
pub fn php_number(text: &str) -> PV {
    let (neg, t) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let int = |digits: &str, radix: u32| -> PV {
        match i64::from_str_radix(digits, radix) {
            Ok(i) => PV::Int(if neg { -i } else { i }),
            // integer overflow gives a float
            Err(_) => {
                let f = digits.chars().fold(0f64, |acc, c| acc * radix as f64 + c.to_digit(radix).unwrap_or(0) as f64);
                PV::Float(if neg { -f } else { f })
            }
        }
    };
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return int(h, 16);
    }
    if let Some(b) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        return int(b, 2);
    }
    if t.contains(['.', 'e', 'E']) {
        let f: f64 = t.parse().unwrap_or(0.0);
        return PV::Float(if neg { -f } else { f });
    }
    if t.len() > 1 && t.starts_with('0') && t.bytes().all(|c| (b'0'..=b'7').contains(&c)) {
        return int(&t[1..], 8);
    }
    int(t, 10)
}

/// PHP's string of a float (precision 14): `7.5`, `1000`, `1.0E+20`, `1.0E-5`
pub fn php_float_to_string(f: f64) -> String {
    if f.is_nan() {
        return "NAN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "INF".into() } else { "-INF".into() };
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let sci = format!("{:.13e}", f);
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let sign = if neg { "-" } else { "" };
    if !(-4..14).contains(&exp) {
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        return format!("{sign}{}.{rest}E{}{}", &digits[..1], if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    if exp < 0 {
        format!("{sign}0.{}{digits}", "0".repeat((-exp - 1) as usize))
    } else if digits.len() as i32 <= exp + 1 {
        format!("{sign}{digits}{}", "0".repeat((exp + 1) as usize - digits.len()))
    } else {
        format!("{sign}{}.{}", &digits[..(exp + 1) as usize], &digits[(exp + 1) as usize..])
    }
}

/// A PHP 8 numeric string (leading and trailing whitespace allowed)
fn php_numeric(s: &str) -> Option<f64> {
    let t = s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C'));
    let b = t.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut nd = i - ds;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let fs = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        nd += i - fs;
    }
    if nd == 0 {
        return None;
    }
    if i < b.len() && matches!(b[i], b'e' | b'E') {
        let save = i;
        i += 1;
        if i < b.len() && matches!(b[i], b'+' | b'-') {
            i += 1;
        }
        let es = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == es {
            i = save;
        }
    }
    if i != b.len() {
        return None;
    }
    t.parse().ok()
}

/// PHP 8 loose comparison (`<=>` of `==`, `<`, ...)
pub fn php_cmp(a: &PV, b: &PV) -> Option<Ordering> {
    use PV::*;
    let num = |v: &PV| match v {
        Int(i) => Some(*i as f64),
        Float(f) => Some(*f),
        _ => None,
    };
    match (a, b) {
        (Null, Null) => Some(Ordering::Equal),
        (Bool(_), _) | (_, Bool(_)) => Some(a.truthy().cmp(&b.truthy())),
        (Null, Str(s)) => Some("".cmp(s.as_str())),
        (Str(s), Null) => Some(s.as_str().cmp("")),
        (Null, _) | (_, Null) => Some(a.truthy().cmp(&b.truthy())),
        (Int(x), Int(y)) => Some(x.cmp(y)),
        (Int(_) | Float(_), Int(_) | Float(_)) => num(a).unwrap().partial_cmp(&num(b).unwrap()),
        (Int(_) | Float(_), Str(s)) => match php_numeric(s) {
            Some(y) => num(a).unwrap().partial_cmp(&y),
            None => Some(a.to_php_string().as_str().cmp(s.as_str())),
        },
        (Str(s), Int(_) | Float(_)) => match php_numeric(s) {
            Some(x) => x.partial_cmp(&num(b).unwrap()),
            None => Some(s.as_str().cmp(b.to_php_string().as_str())),
        },
        (Str(x), Str(y)) => match (php_numeric(x), php_numeric(y)) {
            (Some(p), Some(q)) => p.partial_cmp(&q),
            _ => Some(x.as_str().cmp(y.as_str())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_comparisons() {
        assert_eq!(php_number("0x1A"), PV::Int(26));
        assert_eq!(php_number("010"), PV::Int(8));
        assert_eq!(php_number("-0b11"), PV::Int(-3));
        assert_eq!(php_number("1e3"), PV::Float(1000.0));
        assert_eq!(php_float_to_string(1000.0), "1000");
        assert_eq!(php_float_to_string(7.5), "7.5");
        assert_eq!(php_float_to_string(1e20), "1.0E+20");
        assert_eq!(php_float_to_string(0.00001), "1.0E-5");
        assert_eq!(php_float_to_string(0.0001), "0.0001");
        assert_eq!(php_float_to_string(0.1 + 0.2), "0.3");
        assert_eq!(php_cmp(&PV::Str("5".into()), &PV::Float(5.0)), Some(Ordering::Equal));
        assert_eq!(php_cmp(&PV::Str("Hello".into()), &PV::Int(0)), Some(Ordering::Greater));
        assert_eq!(php_cmp(&PV::Str("".into()), &PV::Null), Some(Ordering::Equal));
        assert_eq!(php_cmp(&PV::Str("0".into()), &PV::Null), Some(Ordering::Greater));
        assert_eq!(php_cmp(&PV::Str("7.50".into()), &PV::Str("7.5".into())), Some(Ordering::Equal));
    }
}
