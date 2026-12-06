//! GridFieldPaginator (framework/src/Forms/GridField/GridFieldPaginator.php) – limits the list to
//! one page and renders the pagination row.

use std::any::Any;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::json::Json;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent, GridRecord};
use super::grid_field_form_action::GridFieldFormAction;
use super::grid_state::GridStateData;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldPaginator`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldPaginator";
/// GridFieldPaginator.default_items_per_page
pub const DEFAULT_ITEMS_PER_PAGE: i64 = 15;

/// `GridFieldPaginator`: pages the list and renders the pagination row.
pub struct GridFieldPaginator {
    /// `$itemsPerPage`.
    pub items_per_page: i64,
    total_items: Cell<i64>,
}

impl GridFieldPaginator {
    /// `GridFieldPaginator::__construct($itemsPerPage = null)`: None or a non-positive value uses `DEFAULT_ITEMS_PER_PAGE`.
    pub fn new(items_per_page: Option<i64>) -> GridFieldPaginator {
        GridFieldPaginator { items_per_page: items_per_page.filter(|n| *n > 0).unwrap_or(DEFAULT_ITEMS_PER_PAGE), total_items: Cell::new(0) }
    }

    fn current_page(gf: &GridField) -> i64 {
        gf.with_state(|s| match s.child("GridFieldPaginator").get("currentPage") {
            Some(Json::Int(i)) => *i,
            Some(Json::Str(s)) => s.parse().unwrap_or(0),
            Some(Json::Float(f)) => *f as i64,
            _ => 1,
        })
    }

    /// getTemplateParameters()
    pub fn template_parameters(&self, gf: &GridField, r: &Renderer) -> Option<ArrayData> {
        let total = self.total_items.get();
        if total == 0 {
            return None;
        }
        let current = Self::current_page(gf);
        let per = self.items_per_page;
        let mut total_pages = 1;
        let mut first = 1;
        let mut last = total;
        if per > 0 {
            total_pages = ((total + per - 1) / per).max(1);
            first = ((current - 1) * per + 1).min(total);
            last = (current * per).min(total);
        }
        if total_pages == 1 {
            return Some(ArrayData::new([
                ("OnlyOnePage", Value::Bool(true)),
                ("FirstShownRecord", Value::Int(first)),
                ("LastShownRecord", Value::Int(last)),
                ("NumRecords", Value::Int(total)),
                ("NumPages", Value::Int(total_pages)),
            ]));
        }
        let e = r.engine;
        let button = |name: &str, label_key: &str, label: &str, page: i64, icon: &str, class: &str, disabled: bool| {
            let text = e.translate(&format!("{CLASS}.{label_key}"), label);
            let mut a = GridFieldFormAction::new(name, "", "paginate", PhpValue::Int(page))
                .add_extra_class(&format!("btn btn-secondary btn--no-text btn-sm ss-gridfield-pagination-action {class}"))
                .set_attribute("title", &text)
                .set_attribute("aria-label", &text);
            a.icon = Some(icon.to_string());
            if disabled {
                a = a.disabled();
            }
            Value::html(a.field(gf, r))
        };
        let first_page = button("pagination_first", "First", "First", 1, "angle-double-left", "ss-gridfield-firstpage", current == 1);
        let prev_page = button("pagination_prev", "Previous", "Previous", if current <= 1 { 1 } else { current - 1 }, "angle-left", "ss-gridfield-previouspage", current == 1);
        let next_page = button(
            "pagination_next",
            "Next",
            "Next",
            if current >= total_pages { total_pages } else { current + 1 },
            "angle-right",
            "ss-gridfield-nextpage",
            current == total_pages,
        );
        let last_page = button("pagination_last", "Last", "Last", total_pages, "angle-double-right", "ss-gridfield-lastpage", current == total_pages);
        let input_title = e.t(&format!("{CLASS}.InputTitle"), "Current page, currently {current} of {total}", &[("current", current.to_string()), ("total", total_pages.to_string())]);
        let aria = match gf.title.as_deref().filter(|t| !t.is_empty()) {
            Some(t) => t.to_string(),
            None => gf.model.plural_name.clone(),
        };
        let aria_label = e.t(&format!("{CLASS}.PaginationForTitle"), "Pagination for {title}", &[("title", aria)]);
        Some(ArrayData::new([
            ("OnlyOnePage", Value::Bool(false)),
            ("FirstPage", first_page),
            ("PreviousPage", prev_page),
            ("CurrentPageNum", Value::Int(current)),
            ("NumPages", Value::Int(total_pages)),
            ("NextPage", next_page),
            ("LastPage", last_page),
            ("FirstShownRecord", Value::Int(first)),
            ("LastShownRecord", Value::Int(last)),
            ("NumRecords", Value::Int(total)),
            ("InputTitle", Value::text(input_title)),
            ("AriaLabel", Value::text(aria_label)),
        ]))
    }
}

impl GridFieldComponent for GridFieldPaginator {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let params = self.template_parameters(gf, r)?;
        let mut overlay = HashMap::new();
        overlay.insert("colspan".to_string(), Value::Int(gf.column_count() as i64));
        Some(vec![("footer".into(), render_with(r, &[&format!("{CLASS}_Row")], params.value(), overlay))])
    }

    fn is_data_manipulator(&self) -> bool {
        true
    }

    fn manipulate(&self, gf: &GridField, list: Vec<Rc<dyn GridRecord>>, r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
        let total = match &gf.paged_source {
            Some(source) => source.count(),
            None => list.len() as i64,
        };
        self.total_items.set(total);
        let mut current = Self::current_page(gf);
        let mut start = self.items_per_page * (current - 1);
        if start >= total {
            current = 1;
            start = 0;
            gf.with_state(|s| s.child("GridFieldPaginator").set("currentPage", Json::Int(current)));
        }
        if let Some(source) = &gf.paged_source {
            // `$dataList->limit($itemsPerPage, $startRow)`: the page in SQL, with the header's sort
            let (col, dir) = super::grid_field_sortable_header::state(gf);
            let sort = (!col.is_empty()).then_some((col, dir));
            return source.page(sort, self.items_per_page, start.max(0), r);
        }
        list.into_iter().skip(start.max(0) as usize).take(self.items_per_page as usize).collect()
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["paginate".into()]
    }

    fn handle_action(&self, gf: &GridField, action: &str, args: &PhpValue, _data: &[(String, String)], _ctx: &super::grid_field::GridActionContext) -> Result<(), crate::orm::data_object::OrmError> {
        if action != "paginate" {
            return Ok(());
        }
        let page = args.as_int().unwrap_or(0);
        gf.with_state(|s| s.child("GridFieldPaginator").set("currentPage", Json::Int(page)));
        Ok(())
    }

    fn init_default_state(&self, state: &mut GridStateData) {
        state.child("GridFieldPaginator").init_defaults(&[("currentPage", Json::Int(1)), ("itemsPerPage", Json::Int(self.items_per_page))]);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
