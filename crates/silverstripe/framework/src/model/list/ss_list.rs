//! `SilverStripe\Model\List\SS_List` – the list interface the in-memory lists share (ArrayList and the
//! ListDecorator subclasses GroupedList / PaginatedList).

use super::array_list::ArrayList;
use crate::view::value::Value;

/// `SS_List`: the shared list interface (count, exists, first, last derived from `to_array()`).
pub trait SsList {
    /// the items in list order (toArray())
    fn to_array(&self) -> Vec<Value>;
    /// `count()`.
    fn count(&self) -> usize {
        self.to_array().len()
    }
    /// `exists()`: whether the list has items.
    fn exists(&self) -> bool {
        self.count() > 0
    }
    /// `first()`: null when empty.
    fn first(&self) -> Value {
        self.to_array().first().cloned().unwrap_or(Value::Null)
    }
    /// `last()`: null when empty.
    fn last(&self) -> Value {
        self.to_array().last().cloned().unwrap_or(Value::Null)
    }
}

impl SsList for ArrayList {
    fn to_array(&self) -> Vec<Value> {
        self.items.clone()
    }
    fn count(&self) -> usize {
        ArrayList::count(self)
    }
    fn exists(&self) -> bool {
        ArrayList::exists(self)
    }
    fn first(&self) -> Value {
        ArrayList::first(self)
    }
    fn last(&self) -> Value {
        ArrayList::last(self)
    }
}
