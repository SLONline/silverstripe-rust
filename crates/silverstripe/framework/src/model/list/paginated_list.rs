//! `SilverStripe\Model\List\PaginatedList` – a ListDecorator that shows one page of its list, with the page
//! links of the templates (Pages, PaginationSummary, NextLink …).

use std::cell::Cell;
use std::rc::Rc;

use super::array_list::{self, ArrayList};
use crate::model::array_data::ArrayData;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `PaginatedList`: one page of an `ArrayList`, with the page links templates use.
pub struct PaginatedList {
    /// The decorated list.
    pub list: ArrayList,
    /// `$request[$getVar]` (the request vars of the constructor)
    pub request_vars: Vec<(String, String)>,
    /// `$request->getURL(true)` when the request is an HTTPRequest (else the current request's)
    pub url: String,
    /// `$getVar`: the request variable holding the page start ("start").
    pub get_var: String,
    /// `$pageLength`: items per page (10); 0 shows all items on one page.
    pub page_length: i64,
    page_start: Cell<Option<i64>>,
    total_items: Cell<Option<i64>>,
    /// `$limitItems`: whether the iterator limits the list to the current page (true).
    pub limit_items: bool,
}

impl PaginatedList {
    /// __construct($list, $request)
    pub fn new(list: ArrayList, request_vars: Vec<(String, String)>, url: &str) -> PaginatedList {
        PaginatedList {
            list,
            request_vars,
            url: url.into(),
            get_var: "start".into(),
            page_length: 10,
            page_start: Cell::new(None),
            total_items: Cell::new(None),
            limit_items: true,
        }
    }

    /// As a template value.
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// `setPaginationGetVar()`.
    pub fn set_pagination_get_var(&mut self, var: &str) {
        self.get_var = var.into();
    }

    /// `setPageLength()`.
    pub fn set_page_length(&mut self, length: i64) {
        self.page_length = length;
    }

    /// `setCurrentPage()`: sets the page start to `(page - 1) * pageLength`.
    pub fn set_current_page(&mut self, page: i64) {
        self.page_start.set(Some((page - 1) * self.page_length));
    }

    /// `setPageStart()`.
    pub fn set_page_start(&mut self, start: i64) {
        self.page_start.set(Some(start));
    }

    /// `setTotalItems()`: overrides the list count.
    pub fn set_total_items(&mut self, items: i64) {
        self.total_items.set(Some(items));
    }

    /// `setLimitItems()`.
    pub fn set_limit_items(&mut self, limit: bool) {
        self.limit_items = limit;
    }

    /// getPageStart(): `$request[$getVar]` when > 0
    pub fn get_page_start(&self) -> i64 {
        if let Some(s) = self.page_start.get() {
            return s;
        }
        let v = self.request_vars.iter().find(|(k, _)| *k == self.get_var).map(|(_, v)| v.as_str());
        let start = match v.and_then(crate::php_ops::numeric_str) {
            Some(n) if n > 0.0 => crate::php_serialize::PhpValue::Str(v.unwrap().into()).to_int(),
            _ => 0,
        };
        self.page_start.set(Some(start));
        start
    }

    /// `getTotalItems()`: the set total, else the list count.
    pub fn get_total_items(&self) -> i64 {
        if let Some(t) = self.total_items.get() {
            return t;
        }
        let t = self.list.count() as i64;
        self.total_items.set(Some(t));
        t
    }

    fn list_for_current_page(&self) -> ArrayList {
        if self.limit_items && self.page_length != 0 {
            self.list.limit(Some(self.page_length), self.get_page_start()).unwrap_or_default()
        } else {
            self.list.clone()
        }
    }

    /// `CurrentPage()`: the 1-based number of the current page.
    pub fn current_page(&self) -> i64 {
        if self.page_length != 0 {
            (self.get_page_start() as f64 / self.page_length as f64).floor() as i64 + 1
        } else {
            1
        }
    }

    /// `TotalPages()`.
    pub fn total_pages(&self) -> i64 {
        if self.page_length != 0 {
            (self.get_total_items() as f64 / self.page_length as f64).ceil() as i64
        } else {
            self.get_total_items().min(1)
        }
    }

    fn link(&self, start: i64) -> String {
        crate::forms::grid_field::grid_field::set_get_var(&self.get_var, &start.to_string(), &self.url)
    }

    fn page(&self, num: Option<i64>, link: Option<String>, current: bool) -> Value {
        ArrayData::new(vec![
            ("PageNum", num.map(Value::Int).unwrap_or(Value::Null)),
            ("Link", link.map(Value::text).unwrap_or(Value::Null)),
            ("CurrentBool", Value::Bool(current)),
        ])
        .value()
    }

    /// Pages($max = null)
    pub fn pages(&self, max: Option<i64>) -> ArrayList {
        let (start, end) = match max.filter(|m| *m != 0) {
            Some(max) => {
                let mut start = self.current_page() - (max as f64 / 2.0).floor() as i64 - 1;
                let mut end = self.current_page() + (max as f64 / 2.0).floor() as i64;
                if start < 0 {
                    start = 0;
                    end = max;
                }
                if end > self.total_pages() {
                    end = self.total_pages();
                    start = (end - max).max(0);
                }
                (start, end)
            }
            None => (0, self.total_pages()),
        };
        let current = self.current_page();
        ArrayList::new((start..end).map(|i| self.page(Some(i + 1), Some(self.link(i * self.page_length)), current == i + 1)).collect())
    }

    /// PaginationSummary($context = 4)
    pub fn pagination_summary(&self, context: i64) -> ArrayList {
        let current = self.current_page();
        let total = self.total_pages();
        let context = if context % 2 != 0 { context - 1 } else { context };
        let offset = if current == 1 || current == total { context } else { (context as f64 / 2.0).floor() as i64 };
        let mut left = (current - offset).max(1);
        let right = (current + offset).min(total);
        let range = (current - offset)..=(current + offset);
        if left + context > total {
            left = total - context;
        }
        let mut result = vec![];
        for i in 0..total {
            let num = i + 1;
            let empty_range = num != 1 && num != total && (num == left - 1 || num == right + 1);
            if empty_range {
                result.push(self.page(None, None, false));
            } else if num == 1 || num == total || range.contains(&num) {
                result.push(self.page(Some(num), Some(self.link(i * self.page_length)), current == num));
            }
        }
        ArrayList::new(result)
    }

    /// `FirstItem()`: the 1-based position of the first item on the current page.
    pub fn first_item(&self) -> i64 {
        match self.get_page_start() {
            0 => 1,
            s => s + 1,
        }
    }

    /// `LastItem()`: the 1-based position of the last item on the current page.
    pub fn last_item(&self) -> i64 {
        if self.page_length == 0 {
            return self.get_total_items();
        }
        match self.get_page_start() {
            0 => self.page_length.min(self.get_total_items()),
            s => (s + self.page_length).min(self.get_total_items()),
        }
    }
}

impl ViewData for PaginatedList {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let int_arg = |i: usize| args.get(i).map(|a| crate::php_serialize::PhpValue::Str(a.raw(r)).to_int());
        Some(match name {
            "pages" => self.pages(int_arg(0)).value(),
            "paginationsummary" => self.pagination_summary(int_arg(0).unwrap_or(4)).value(),
            "currentpage" => Value::Int(self.current_page()),
            "totalpages" => Value::Int(self.total_pages()),
            "morethanonepage" => Value::Bool(self.total_pages() > 1),
            "firstpage" => Value::Bool(self.current_page() == 1),
            "notfirstpage" => Value::Bool(self.current_page() != 1),
            "lastpage" => Value::Bool(self.current_page() >= self.total_pages()),
            "notlastpage" => Value::Bool(self.current_page() < self.total_pages()),
            "firstitem" => Value::Int(self.first_item()),
            "lastitem" => Value::Int(self.last_item()),
            "firstlink" => Value::text(self.link(0)),
            "lastlink" => Value::text(self.link((self.total_pages() - 1) * self.page_length)),
            "nextlink" => {
                if self.current_page() < self.total_pages() {
                    Value::text(self.link(self.get_page_start() + self.page_length))
                } else {
                    Value::Null
                }
            }
            "prevlink" => {
                if self.current_page() != 1 {
                    Value::text(self.link(self.get_page_start() - self.page_length))
                } else {
                    Value::Null
                }
            }
            "totalitems" | "gettotalitems" => Value::Int(self.get_total_items()),
            "pagelength" | "getpagelength" => Value::Int(self.page_length),
            "pagestart" | "getpagestart" => Value::Int(self.get_page_start()),
            "count" => Value::Int(self.list_for_current_page().count() as i64),
            // ListDecorator: everything else goes to the list
            _ => return array_list::lookup(&self.list, name, args, r),
        })
    }
    fn exists(&self) -> bool {
        self.list.exists()
    }
    fn items(&self) -> Option<Vec<Value>> {
        Some(self.list_for_current_page().items)
    }
}
