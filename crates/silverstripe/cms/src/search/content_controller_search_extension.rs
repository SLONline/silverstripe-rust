//! `SilverStripe\CMS\Search\ContentControllerSearchExtension`: the `SearchForm` action of every page (applied
//! to ContentController by FulltextSearchable::enable()) and its `results` action, which renders the page
//! with the search results.

use std::collections::HashMap;
use std::rc::Rc;

use framework::control::RequestContext;
use framework::forms::field_list::FieldList;
use framework::forms::form_action::FormAction;
use framework::forms::form_field::rc;
use framework::forms::text_field::TextField;
use framework::model::array_data::ArrayData;
use framework::model::list::array_list::ArrayList;
use framework::model::list::paginated_list::PaginatedList;
use framework::orm::data_object::OrmError;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::search::fulltext_searchable;
use framework::view::value::Value;
use framework::view::Engine;

use super::search_form::{SearchForm, CLASS as SEARCH_FORM};
use crate::controller::AppConfig;
use crate::controllers::content_controller::ContentController;
use crate::model::{SiteTree, SiteTreeStore};
use crate::view::{PageData, ReqState};

/// The PHP class name of ContentControllerSearchExtension.
pub const CLASS: &str = "SilverStripe\\CMS\\Search\\ContentControllerSearchExtension";
/// allowed_actions
pub const ACTION: &str = "SearchForm";

/// The extension is applied (FulltextSearchable::enable() was called)
pub fn is_applied() -> bool {
    fulltext_searchable::is_enabled()
}

/// SearchForm(): the site search form of the page, with the request's `Search` var. `form_link` is the
/// controller's `Link('SearchForm')`, `$page->Link('SearchForm')` (the homepage's has its URL segment).
pub fn search_form(e: &Engine, form_link: &str, search: Option<&str>) -> SearchForm {
    let search_text = search.filter(|s| !s.is_empty() && *s != "0").unwrap_or("");
    let placeholder = e.translate(&format!("{SEARCH_FORM}.SEARCH"), "Search");
    let mut field = TextField::new("Search", Some(PhpValue::Bool(false)), PhpValue::Str(search_text.to_string()), None);
    field.form_field.set_attribute("placeholder", PhpValue::Str(placeholder));
    let fields = FieldList::new(vec![rc(field)]);
    let actions = FieldList::new(vec![rc(FormAction::new("results", &e.translate(&format!("{SEARCH_FORM}.GO"), "Go")))]);
    let mut form = SearchForm::new(e, None, "SearchForm", Some(fields), Some(actions));
    form.form.set_form_action(form_link);
    if let Some(classes) = fulltext_searchable::get_searchable_classes() {
        // only SiteTree and File can be enabled
        let _ = form.classes_to_search(&classes);
    }
    form
}

/// results(): the page rendered with `Page_results` / `Page`, customised with the results, the query and the title
/// (`vars`: the request vars)
pub fn results(page: Rc<SiteTree>, store: DataStore, req: &RequestContext, vars: &[(String, String)], engine: &Engine, cfg: &AppConfig) -> Result<String, OrmError> {
    let var = |n: &str| vars.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    let form = search_form(engine, "", var("Search"));
    let st = Rc::new(ReqState { store, current: page, generator: cfg.generator.clone() });
    let store = &st.store;
    let found = form.get_results(store, var("Search"), var("start"))?;
    let items: Vec<Value> = found
        .items
        .iter()
        .map(|o| match store.page_by_id(o.id()).filter(|_| !is_file(o.class())) {
            Some(p) => PageData::value(p, &st),
            None => ArrayData::from_pairs(o.record().iter().map(|(k, v)| (k.clone(), Value::varchar(v.to_php_string()))).collect()).value(),
        })
        .collect();
    let url = format!("/{}", req.url);
    let mut list = PaginatedList::new(ArrayList::new(items), vars.to_vec(), &url);
    list.set_page_start(found.page_start);
    list.set_page_length(found.page_length);
    list.set_total_items(found.total_items);
    list.limit_items = false;
    // customise(): the template lookups are lower case
    let mut data = HashMap::new();
    data.insert("results".to_string(), list.value());
    data.insert("query".to_string(), Value::text(var("Search").unwrap_or("")));
    data.insert("title".to_string(), Value::varchar(engine.translate(&format!("{SEARCH_FORM}.SearchResults"), "Search Results")));
    let templates = vec![("Page_results".to_string(), None), ("Page".to_string(), None)];
    Ok(ContentController::render_in(st, req, engine, cfg, Some(templates), data))
}

fn is_file(class: &str) -> bool {
    framework::orm::data_object_schema::DataObjectSchema::ancestry(class).iter().any(|c| c == assets::FILE_CLASS)
}
