//! `SilverStripe\Model\List\ListDecorator` – a list that forwards to the list it wraps (GroupedList, PaginatedList).
//! In templates the forwarding is the fallback to `array_list::lookup()` in their ViewData impls.

use super::array_list::ArrayList;
use super::grouped_list::GroupedList;
use super::paginated_list::PaginatedList;
use super::ss_list::SsList;
use crate::view::value::Value;

/// `ListDecorator`: access to the list a decorator wraps.
pub trait ListDecorator {
    /// getList()
    fn get_list(&self) -> &ArrayList;
    /// setList()
    fn set_list(&mut self, list: ArrayList);
}

impl ListDecorator for GroupedList {
    fn get_list(&self) -> &ArrayList {
        &self.list
    }
    fn set_list(&mut self, list: ArrayList) {
        self.list = list;
    }
}

impl ListDecorator for PaginatedList {
    fn get_list(&self) -> &ArrayList {
        &self.list
    }
    fn set_list(&mut self, list: ArrayList) {
        self.list = list;
    }
}

impl SsList for GroupedList {
    fn to_array(&self) -> Vec<Value> {
        self.get_list().to_array()
    }
}

/// PaginatedList: toArray() / count() are the current page (getListForCurrentPage()); first() / last() /
/// exists() stay ListDecorator's, forwarded to the whole list
impl SsList for PaginatedList {
    fn to_array(&self) -> Vec<Value> {
        use crate::view::value::ViewData;
        self.items().unwrap_or_default()
    }
    fn exists(&self) -> bool {
        self.get_list().exists()
    }
    fn first(&self) -> Value {
        self.get_list().first()
    }
    fn last(&self) -> Value {
        self.get_list().last()
    }
}
