//! SilverStripe\ORM\RelationList: a DataList of the records related to one (or several) foreign IDs,
//! with add / remove callbacks (Sminnee\CallbackList\CallbackList).

use std::rc::Rc;

use crate::php_serialize::{Key, PhpValue};

/// Sminnee\CallbackList\CallbackList: callbacks called in order, optionally by name
pub struct CallbackList<A: ?Sized> {
    callbacks: Vec<(Key, Rc<dyn Fn(&A)>)>,
}

impl<A: ?Sized> Default for CallbackList<A> {
    fn default() -> Self {
        CallbackList { callbacks: vec![] }
    }
}

impl<A: ?Sized> Clone for CallbackList<A> {
    fn clone(&self) -> Self {
        CallbackList { callbacks: self.callbacks.clone() }
    }
}

impl<A: ?Sized> CallbackList<A> {
    /// add($callback, $name)
    pub fn add(&mut self, callback: Rc<dyn Fn(&A)>, name: Option<&str>) {
        match name {
            Some(n) => {
                if let Some(slot) = self.callbacks.iter_mut().find(|(k, _)| *k == Key::Str(n.into())) {
                    slot.1 = callback;
                } else {
                    self.callbacks.push((Key::Str(n.into()), callback));
                }
            }
            None => {
                let next = self.callbacks.iter().filter_map(|(k, _)| if let Key::Int(i) = k { Some(*i + 1) } else { None }).max().unwrap_or(0);
                self.callbacks.push((Key::Int(next), callback));
            }
        }
    }

    /// remove($name)
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.callbacks.len();
        self.callbacks.retain(|(k, _)| *k != Key::Str(name.into()));
        before != self.callbacks.len()
    }

    /// clear()
    pub fn clear(&mut self) {
        self.callbacks.clear();
    }

    /// get($name)
    pub fn get(&self, name: &str) -> Option<Rc<dyn Fn(&A)>> {
        self.callbacks.iter().find(|(k, _)| *k == Key::Str(name.into())).map(|(_, c)| c.clone())
    }

    /// getAll()
    pub fn get_all(&self) -> Vec<Rc<dyn Fn(&A)>> {
        self.callbacks.iter().map(|(_, c)| c.clone()).collect()
    }

    /// call(...$args)
    pub fn call(&self, args: &A) {
        for (_, c) in &self.callbacks {
            c(args);
        }
    }
}

/// `Foreign.ID`: one owner ID or several (forForeignID() with an array)
#[derive(Clone, Debug, PartialEq)]
pub enum ForeignId {
    /// a single owner ID
    One(i64),
    /// several owner IDs
    Many(Vec<i64>),
}

impl ForeignId {
    /// forForeignID($id): an array of one ID is that ID
    pub fn from_ids(ids: Vec<i64>) -> ForeignId {
        if ids.len() == 1 { ForeignId::One(ids[0]) } else { ForeignId::Many(ids) }
    }

    /// empty($foreignID)
    pub fn is_empty(&self) -> bool {
        match self {
            ForeignId::One(i) => *i == 0,
            ForeignId::Many(v) => v.is_empty(),
        }
    }
}

/// The DataList.use_placeholders_for_integer_ids config (false)
pub const USE_PLACEHOLDERS_FOR_INTEGER_IDS: bool = false;

/// prepareForeignIDsForWhereInClause(): integer IDs inline, otherwise `?` placeholders
pub fn prepare_foreign_ids_for_where_in_clause(ids: &[PhpValue]) -> String {
    let placeholders = || vec!["?"; ids.len()].join(", ");
    if USE_PLACEHOLDERS_FOR_INTEGER_IDS {
        return placeholders();
    }
    for id in ids {
        let s = id.to_php_string();
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) || !id.loose_eq(&PhpValue::Int(id.to_int())) {
            return placeholders();
        }
    }
    ids.iter().map(|i| i.to_php_string()).collect::<Vec<_>>().join(", ")
}

/// The shared part of RelationList: foreign ID and the callbacks
pub trait RelationList {
    /// getForeignID()
    fn get_foreign_id(&self) -> Option<&ForeignId>;
    /// foreignIDFilter($id): `[$predicate => $parameters]` restricting the list to the foreign ID(s)
    fn foreign_id_filter(&self, id: Option<&ForeignId>) -> Result<Option<(String, Vec<PhpValue>)>, String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn callbacks_and_ids() {
        let log = Rc::new(RefCell::new(vec![]));
        let mut cl: CallbackList<[i64]> = CallbackList::default();
        let l = log.clone();
        cl.add(Rc::new(move |ids: &[i64]| l.borrow_mut().push(ids.len())), Some("a"));
        let l = log.clone();
        cl.add(Rc::new(move |_ids: &[i64]| l.borrow_mut().push(99)), None);
        cl.call(&[1, 2]);
        assert_eq!(*log.borrow(), vec![2, 99]);
        assert!(cl.remove("a"));
        assert!(!cl.remove("a"));
        assert_eq!(cl.get_all().len(), 1);
        assert_eq!(prepare_foreign_ids_for_where_in_clause(&[PhpValue::Int(1), PhpValue::str("2")]), "1, 2");
        assert_eq!(prepare_foreign_ids_for_where_in_clause(&[PhpValue::Int(1), PhpValue::str("x")]), "?, ?");
        assert_eq!(ForeignId::from_ids(vec![5]), ForeignId::One(5));
    }
}
