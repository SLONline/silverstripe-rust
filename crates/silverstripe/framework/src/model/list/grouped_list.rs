//! `SilverStripe\Model\List\GroupedList` – a ListDecorator that groups the items of its list by a field.

use std::rc::Rc;

use super::array_list::{self, ArrayList};
use crate::model::array_data::ArrayData;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `GroupedList`: wraps an `ArrayList` and groups its items (`groupBy()`, `GroupedBy()`).
#[derive(Clone, Default)]
pub struct GroupedList {
    /// The decorated list.
    pub list: ArrayList,
}

impl GroupedList {
    /// `new GroupedList($list)`.
    pub fn new(list: ArrayList) -> GroupedList {
        GroupedList { list }
    }

    /// As a template value.
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// groupBy($index): the groups in order of their first item (PHP array keys: the key as a string)
    pub fn group_by(&self, index: &str, r: &Renderer) -> Vec<(Value, ArrayList)> {
        let mut result: Vec<(String, Value, ArrayList)> = vec![];
        for item in &self.list.items {
            let key = array_list::extract_value(item, index, r);
            // array keys: null and false become '', true 1, numeric strings ints
            let k = key.raw(r);
            match result.iter_mut().find(|(rk, _, _)| *rk == k) {
                Some((_, _, l)) => l.push(item.clone()),
                None => result.push((k, key, ArrayList::new(vec![item.clone()]))),
            }
        }
        result.into_iter().map(|(_, v, l)| (v, l)).collect()
    }

    /// GroupedBy($index, $children = 'Children'): ArrayData of the key and a GroupedList of its items
    pub fn grouped_by(&self, index: &str, children: &str, r: &Renderer) -> ArrayList {
        let items = self
            .group_by(index, r)
            .into_iter()
            .map(|(key, list)| {
                // `$result[$key]`: the key of a PHP array (an int for an int-like string)
                let key = match key.raw(r) {
                    k if k.parse::<i64>().is_ok_and(|i| i.to_string() == k) => Value::Int(k.parse().unwrap()),
                    k => Value::text(k),
                };
                ArrayData::new(vec![(index, key), (children, GroupedList::new(list).value())]).value()
            })
            .collect();
        ArrayList::new(items)
    }
}

impl ViewData for GroupedList {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "groupedby" => {
                let index = args.first().map(|a| a.raw(r)).unwrap_or_default();
                let children = args.get(1).map(|a| a.raw(r)).unwrap_or_else(|| "Children".into());
                Some(self.grouped_by(&index, &children, r).value())
            }
            _ => array_list::lookup(&self.list, name, args, r),
        }
    }
    fn exists(&self) -> bool {
        self.list.exists()
    }
    fn items(&self) -> Option<Vec<Value>> {
        Some(self.list.items.clone())
    }
}
