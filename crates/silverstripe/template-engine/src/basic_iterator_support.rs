//! `SilverStripe\TemplateEngine\BasicIteratorSupport` – `$Pos`, `$IsFirst`, `$EvenOdd`, … inside
//! `<% loop %>` (and with position 0 of 1 outside of one).

use framework::view::value::Value;

use crate::template_iterator_provider::TemplateIteratorProvider;

/// `BasicIteratorSupport`: the position of the current item in a loop and the number of items.
#[derive(Clone, Copy, Debug)]
pub struct BasicIteratorSupport {
    iterator_pos: i64,
    iterator_total_items: i64,
}

impl Default for BasicIteratorSupport {
    fn default() -> Self {
        BasicIteratorSupport { iterator_pos: 0, iterator_total_items: 1 }
    }
}

impl TemplateIteratorProvider for BasicIteratorSupport {
    fn get_template_iterator_variables() -> &'static [&'static str] {
        &[
            "IsFirst", "IsLast", "FirstLast", "Middle", "MiddleString", "Even", "Odd", "EvenOdd", "Pos", "FromEnd",
            "TotalItems", "Modulus", "MultipleOf",
        ]
    }

    fn iterator_properties(&mut self, pos: usize, total_items: usize) {
        self.iterator_pos = pos as i64;
        self.iterator_total_items = total_items as i64;
    }
}

impl BasicIteratorSupport {
    /// The iterator variables of item `pos` (0-based) of `total_items` (iteratorProperties()).
    pub fn new(pos: usize, total_items: usize) -> Self {
        let mut s = BasicIteratorSupport::default();
        s.iterator_properties(pos, total_items);
        s
    }

    /// `IsFirst()`.
    pub fn is_first(&self) -> bool {
        self.iterator_pos == 0
    }

    /// `IsLast()`.
    pub fn is_last(&self) -> bool {
        self.iterator_pos == self.iterator_total_items - 1
    }

    /// `FirstLast()`: `first`, `last`, `first last` or none.
    pub fn first_last(&self) -> Option<&'static str> {
        if self.is_first() && self.is_last() {
            return Some("first last");
        }
        if self.is_first() {
            return Some("first");
        }
        if self.is_last() {
            return Some("last");
        }
        None
    }

    /// `Middle()`: neither the first nor the last item.
    pub fn middle(&self) -> bool {
        !self.is_first() && !self.is_last()
    }

    /// `MiddleString()`: `middle` for a middle item.
    pub fn middle_string(&self) -> Option<&'static str> {
        if self.middle() { Some("middle") } else { None }
    }

    /// `Even($startIndex)`.
    pub fn even(&self, start_index: i64) -> bool {
        !self.odd(start_index)
    }

    /// `Odd($startIndex)`.
    pub fn odd(&self, start_index: i64) -> bool {
        (self.iterator_pos + start_index) % 2 != 0
    }

    /// `EvenOdd($startIndex)`: `even` or `odd`.
    pub fn even_odd(&self, start_index: i64) -> &'static str {
        if self.even(start_index) { "even" } else { "odd" }
    }

    /// `Pos($startIndex)`: the position counted from `start_index`.
    pub fn pos(&self, start_index: i64) -> i64 {
        self.iterator_pos + start_index
    }

    /// `FromEnd($endIndex)`: the position counted from the end, the last item being `end_index`.
    pub fn from_end(&self, end_index: i64) -> i64 {
        self.iterator_total_items - self.iterator_pos + end_index - 1
    }

    /// `TotalItems()`.
    pub fn total_items(&self) -> i64 {
        self.iterator_total_items
    }

    /// PHP `%` – a zero modulus throws DivisionByZeroError; renders as 0 here
    pub fn modulus(&self, m: i64, start_index: i64) -> i64 {
        if m == 0 { 0 } else { (self.iterator_pos + start_index) % m }
    }

    /// `MultipleOf($factor, $offset)`.
    pub fn multiple_of(&self, factor: i64, offset: i64) -> bool {
        self.modulus(factor, offset) == 0
    }

    /// Template call of one of get_template_iterator_variables() (`name` lower-cased)
    pub fn call(&self, name: &str, args: &[Value], r: &framework::view::render::Renderer) -> Option<Value> {
        let arg = |i: usize, d: i64| -> i64 {
            match args.get(i) {
                None | Some(Value::Null) => d,
                Some(Value::Int(n)) => *n,
                Some(Value::Bool(b)) => *b as i64,
                Some(v) => v.raw(r).trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
            }
        };
        let opt = |s: Option<&'static str>| s.map(Value::text).unwrap_or(Value::Null);
        Some(match name {
            "isfirst" => Value::Bool(self.is_first()),
            "islast" => Value::Bool(self.is_last()),
            "firstlast" => opt(self.first_last()),
            "middle" => Value::Bool(self.middle()),
            "middlestring" => opt(self.middle_string()),
            "even" => Value::Bool(self.even(arg(0, 1))),
            "odd" => Value::Bool(self.odd(arg(0, 1))),
            "evenodd" => Value::text(self.even_odd(arg(0, 1))),
            "pos" => Value::Int(self.pos(arg(0, 1))),
            "fromend" => Value::Int(self.from_end(arg(0, 1))),
            "totalitems" => Value::Int(self.total_items()),
            "modulus" => Value::Int(self.modulus(arg(0, 0), arg(1, 1))),
            "multipleof" => Value::Bool(self.multiple_of(arg(0, 0), arg(1, 1))),
            _ => return None,
        })
    }
}
