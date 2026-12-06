//! GridFieldFilterHeader (framework/src/Forms/GridField/GridFieldFilterHeader.php) – the search
//! toggle button and the placeholder of the React search form (SearchContextForm).

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use crate::json::Json;
use crate::php_serialize::PhpValue;
use crate::search::search_context_form::SearchContextForm;
use crate::view::render::Renderer;

use super::grid_field::{GridField, GridFieldComponent, GridFieldList, UrlContext};
use crate::forms::schema::form_schema::FormSchema;
use crate::search::search_context::{get_search_fields, SearchContext, SearchableField};
use crate::search::search_context_form::{build_form, prepare_values_for_search_context};
use super::grid_field_form_action::GridFieldFormAction;
use super::grid_state::GridStateData;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldFilterHeader`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldFilterHeader";

#[derive(Default)]
/// `GridFieldFilterHeader`: the search toggle and the search form placeholder.
pub struct GridFieldFilterHeader {
    /// setSearchField()
    pub search_field: Option<String>,
    /// setPlaceHolderText()
    pub placeholder_text: String,
    /// SearchContext::getSearchParams() after getManipulatedData()
    search_params: RefCell<Vec<(String, String)>>,
}

impl GridFieldFilterHeader {
    /// getSearchContext(): `singleton($modelClass)->getDefaultSearchContext()` – the searchable fields with
    /// their default filters (PartialMatchFilter)
    fn search_context(&self, gf: &GridField) -> SearchContext {
        let specs: Vec<SearchableField> = gf
            .model
            .searchable_fields
            .iter()
            .map(|name| SearchableField {
                name: name.clone(),
                general: true,
                title: gf.model.search_fields.iter().find(|f| f.name == *name).map(|f| f.title.clone()).unwrap_or_default(),
                ..SearchableField::default()
            })
            .collect();
        let filters = SearchContext::default_search_filters(&specs);
        SearchContext::new(&gf.model.class, gf.model.searchable_fields.clone(), filters, specs)
    }

    /// canFilterAnyColumns()
    fn can_filter_any_columns(&self, gf: &GridField) -> bool {
        let m = &gf.model;
        let mut searchable = m.searchable_fields.clone();
        let mut summary: Vec<String> = m.summary_fields.iter().map(|(k, _)| k.clone()).collect();
        searchable.sort();
        summary.sort();
        if !searchable.is_empty() && searchable != summary {
            return true;
        }
        searchable.iter().any(|f| m.filterable.contains(f))
    }

    /// getSearchForm()
    fn search_form(&self, gf: &GridField, r: &Renderer) -> Rc<SearchContextForm> {
        let search = GridFieldFormAction::new("filter", "", "filter", PhpValue::Null);
        let clear = GridFieldFormAction::new("reset", "", "reset", PhpValue::Null);
        let extra = vec![
            ("gridfield".to_string(), Json::str(gf.name.as_str())),
            ("searchAction".to_string(), Json::str(search.state_name(gf))),
            ("clearAction".to_string(), Json::str(clear.state_name(gf))),
        ];
        let placeholder = if self.placeholder_text.is_empty() {
            r.engine.t("SilverStripe\\ORM\\Search\\SearchContextForm.FILTERLABELTEXT", "Search \"{model}\"", &[("model", gf.model.plural_name.clone())])
        } else {
            self.placeholder_text.clone()
        };
        let search_field = self.search_field.clone().unwrap_or_else(|| gf.model.general_search_field.clone());
        let filters = self.search_params.borrow().iter().map(|(k, v)| (k.clone(), Json::str(v.as_str()))).collect();
        Rc::new(SearchContextForm::new(
            format!("GridField_{}_SearchForm", gf.name),
            gf.link("SearchForm/schema"),
            &search_field,
            filters,
            extra,
            placeholder,
        ))
    }
}

impl GridFieldComponent for GridFieldFilterHeader {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        if !self.can_filter_any_columns(gf) {
            return None;
        }
        let form = self.search_form(gf, r);
        let filtered = !self.search_params.borrow().is_empty();
        Some(vec![("before".into(), form.placeholder(filtered, r)), ("buttons-before-right".into(), form.filter_button(filtered, r))])
    }

    fn is_data_manipulator(&self) -> bool {
        true
    }

    /// getManipulatedData(): SearchContext::getQuery() of the filter state on a clone of the list – SQL
    /// filters for a DataList; an ArrayList is filtered in memory (partial matches, the general search
    /// field matches any searchable field)
    fn manipulate(&self, gf: &GridField, list: GridFieldList, r: &Renderer) -> GridFieldList {
        let columns: Vec<(String, Json)> = gf.with_state(|s| s.child("GridFieldFilterHeader").child_array("Columns"));
        let args: Vec<(String, String)> = columns
            .into_iter()
            .map(|(k, v)| {
                let v = match v {
                    Json::Str(s) => s,
                    Json::Int(i) => i.to_string(),
                    _ => String::new(),
                };
                (k, v)
            })
            .filter(|(_, v)| !v.is_empty())
            .collect();
        *self.search_params.borrow_mut() = args.clone();
        if args.is_empty() {
            return list;
        }
        let general = self.search_field.clone().unwrap_or_else(|| gf.model.general_search_field.clone());
        match list {
            GridFieldList::DataList(data_list, record) => {
                // $form->prepareValuesForSearchContext($filterArguments)
                let fields = get_search_fields(&gf.model.search_fields, &general, r.engine);
                let form = build_form(fields, &gf.link(""), &format!("GridField_{}_SearchForm", gf.name), &PhpValue::Array(vec![]));
                let params = prepare_values_for_search_context(&form, args.into_iter().map(|(k, v)| (k, PhpValue::Str(v))).collect());
                let mut context = self.search_context(gf);
                GridFieldList::DataList(context.get_query(params, Some(data_list), None), record)
            }
            GridFieldList::ArrayList(items) => GridFieldList::ArrayList(
                items
                    .into_iter()
                    .filter(|rec| {
                        args.iter().all(|(k, v)| {
                            let needle = v.to_lowercase();
                            if *k == general {
                                gf.model.searchable_fields.iter().any(|f| rec.field(f).raw(r).to_lowercase().contains(&needle))
                            } else if gf.model.searchable_fields.contains(k) {
                                rec.field(k).raw(r).to_lowercase().contains(&needle)
                            } else {
                                // SearchContext::getQuery() skips params without a filter
                                true
                            }
                        })
                    })
                    .collect(),
            ),
        }
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["filter".into(), "reset".into()]
    }

    fn handle_action(&self, gf: &GridField, action: &str, _args: &PhpValue, data: &[(String, String)], _ctx: &super::grid_field::GridActionContext) -> Result<(), crate::orm::data_object::OrmError> {
        let prefix = format!("filter[{}][", gf.name);
        gf.with_state(|s| {
            let h = s.child("GridFieldFilterHeader");
            h.set("Columns", Json::List(vec![]));
            if action == "filter" {
                let cols = h.child("Columns");
                for (k, v) in data {
                    if let Some(rest) = k.strip_prefix(&prefix) {
                        cols.set(rest.trim_end_matches(']'), Json::str(v.as_str()));
                    }
                }
            }
        });
        Ok(())
    }

    /// getURLHandlers(): `GET SearchForm` → getSearchForm(); the form's request handler then takes `schema`
    /// (FormRequestHandler::getSchema(): FormSchema::getMultipartSchema() of the header's parts, the request
    /// URL as the schema ID, `json_encode()`). A model without search fields has no form (null result).
    fn handle_url(&self, gf: &GridField, action: &str, ctx: &UrlContext, r: &Renderer) -> Option<crate::control::Response> {
        if action != "SearchForm" || ctx.rest.first().map(String::as_str) != Some("schema") || ctx.rest.len() != 1 {
            return None;
        }
        let fields = get_search_fields(&gf.model.search_fields, &gf.model.general_search_field, r.engine);
        if fields.count() == 0 {
            return None;
        }
        let form = build_form(fields, &gf.link(""), &format!("GridField_{}_SearchForm", gf.name), &PhpValue::Array(vec![]));
        let parts: Vec<&str> = ctx.schema_header.as_deref().unwrap_or("").split(',').map(str::trim).collect();
        let data = FormSchema::get_multipart_schema(&parts, &ctx.url, Some(&form), None).ok()?;
        Some(crate::control::Response {
            status: 200,
            headers: vec![("content-type", "application/json".into())],
            body: data.json_encode().into(),
        })
    }

    fn init_default_state(&self, state: &mut GridStateData) {
        state.child("GridFieldFilterHeader").init_defaults(&[("Columns", Json::List(vec![]))]);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
