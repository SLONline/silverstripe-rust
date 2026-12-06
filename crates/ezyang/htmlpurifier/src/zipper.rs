//! `HTMLPurifier_Zipper`: a zipper is a purely-functional data structure which contains a focus that
//! can be efficiently manipulated. It is known as a "one-hole context". This mutable variant
//! implements a zipper for a list as a pair of two arrays, laid out as follows:
//!
//! ```text
//!      Base list: 1 2 3 4 [ ] 6 7 8 9
//!     Front list: 1 2 3 4
//!      Back list: 9 8 7 6
//! ```
//!
//! The base list is the list that is represented; the front list is the elements before the hole,
//! the back list the elements after it (reversed, so the head is at the end).

/// `HTMLPurifier_Zipper`
#[derive(Clone, Debug, Default)]
pub struct Zipper<T: Clone> {
    /// the elements before the hole
    pub front: Vec<T>,
    /// the elements after the hole, reversed
    pub back: Vec<T>,
}

impl<T: Clone> Zipper<T> {
    /// `new HTMLPurifier_Zipper($front, $back)`
    pub fn new(front: Vec<T>, back: Vec<T>) -> Self {
        Zipper { front, back }
    }
    /// Creates a zipper from an array, with a hole in the 0-index position.
    pub fn from_array(array: Vec<T>) -> (Zipper<T>, Option<T>) {
        let mut back = array;
        back.reverse();
        let mut z = Zipper { front: Vec::new(), back };
        let t = z.delete();
        (z, t)
    }
    /// Convert zipper back into a normal array, optionally filling in the hole with a value.
    pub fn to_array(&self, t: Option<T>) -> Vec<T> {
        let mut a = self.front.clone();
        if let Some(t) = t {
            a.push(t);
        }
        for x in self.back.iter().rev() {
            a.push(x.clone());
        }
        a
    }
    /// Move hole to the next element.
    pub fn next(&mut self, t: Option<T>) -> Option<T> {
        if let Some(t) = t {
            self.front.push(t);
        }
        self.back.pop()
    }
    /// Iterated hole advancement.
    pub fn advance(&mut self, t: Option<T>, n: usize) -> Option<T> {
        let mut t = t;
        for _ in 0..n {
            t = self.next(t);
        }
        t
    }
    /// Move hole to the previous element.
    pub fn prev(&mut self, t: Option<T>) -> Option<T> {
        if let Some(t) = t {
            self.back.push(t);
        }
        self.front.pop()
    }
    /// Delete contents of current hole, shifting hole to next element.
    pub fn delete(&mut self) -> Option<T> {
        self.back.pop()
    }
    /// Returns true if we are at the end of the list.
    pub fn done(&self) -> bool {
        self.back.is_empty()
    }
    /// Insert element before hole.
    pub fn insert_before(&mut self, t: Option<T>) {
        if let Some(t) = t {
            self.front.push(t);
        }
    }
    /// Insert element after hole.
    pub fn insert_after(&mut self, t: Option<T>) {
        if let Some(t) = t {
            self.back.push(t);
        }
    }
    /// Splice in multiple elements at hole. Functional specification in terms of array_splice:
    /// `$arr1 = $arr; $old1 = array_splice($arr1, $i, $delete, $replacement);` equals
    /// `list($old2, $t) = $z->splice($t, $delete, $replacement);`
    pub fn splice(&mut self, t: Option<T>, delete: usize, replacement: Vec<T>) -> (Vec<T>, Option<T>) {
        let mut old = Vec::new();
        let mut r = t;
        for _ in 0..delete {
            if let Some(x) = r.clone() {
                old.push(x);
            }
            r = self.delete();
        }
        for x in replacement.into_iter().rev() {
            self.insert_after(r);
            r = Some(x);
        }
        (old, r)
    }
}
