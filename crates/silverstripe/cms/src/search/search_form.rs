//! `SilverStripe\CMS\Search\SearchForm`: the site search form (GET, no security token) and its results, a
//! fulltext search of the SiteTree and File records (MySQLDatabase::searchEngine()) the visitor may view.

use std::rc::Rc;
use std::sync::OnceLock;

use regex::{Captures, Regex};

use framework::forms::field_list::FieldList;
use framework::forms::form::Form;
use framework::forms::form_action::FormAction;
use framework::forms::form_field::rc;
use framework::forms::text_field::TextField;
use framework::orm::connect::my_sql_database::{search_engine, SearchOptions, SearchResults};
use framework::orm::data_object::OrmError;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use crate::model::site_tree::CLASS as SITE_TREE_CLASS;
use crate::model::SiteTreeStore;

/// The PHP class name of SearchForm.
pub const CLASS: &str = "SilverStripe\\CMS\\Search\\SearchForm";
const FILE_CLASS: &str = assets::FILE_CLASS;

/// `SilverStripe\CMS\Search\SearchForm`
pub struct SearchForm {
    /// The form.
    pub form: Rc<Form>,
    /// $classesToSearch
    classes_to_search: Vec<String>,
    /// $pageLength
    page_length: i64,
}

impl SearchForm {
    /// __construct($controller, $name = 'SearchForm', $fields = null, $actions = null)
    pub fn new(e: &Engine, controller_link: Option<&str>, name: &str, fields: Option<FieldList>, actions: Option<FieldList>) -> SearchForm {
        let fields = fields.unwrap_or_else(|| {
            FieldList::new(vec![rc(TextField::new("Search", Some(PhpValue::Str(e.translate(&format!("{CLASS}.SEARCH"), "Search"))), PhpValue::Null, None))])
        });
        let actions = actions.unwrap_or_else(|| FieldList::new(vec![rc(FormAction::new("results", &e.translate(&format!("{CLASS}.GO"), "Go")))]));
        let form = Form::new(&[CLASS], name, Some(fields), Some(actions), None, None);
        form.set_controller_link(controller_link);
        form.set_form_method("get", None);
        form.disable_security_token();
        SearchForm { form, classes_to_search: vec![SITE_TREE_CLASS.to_string(), FILE_CLASS.to_string()], page_length: 10 }
    }

    /// classesToSearch(): only SiteTree and File are supported
    pub fn classes_to_search(&mut self, classes: &[String]) -> Result<(), String> {
        let supported = [SITE_TREE_CLASS, FILE_CLASS];
        let illegal: Vec<&str> = classes.iter().map(String::as_str).filter(|c| !supported.contains(c)).collect();
        if !illegal.is_empty() {
            return Err(format!(
                "SearchForm::classesToSearch() passed illegal classes '{}'.  At this stage, only File and SiteTree are allowed",
                illegal.join("', '")
            ));
        }
        self.classes_to_search = classes.to_vec();
        Ok(())
    }

    /// getClassesToSearch()
    pub fn get_classes_to_search(&self) -> &[String] {
        &self.classes_to_search
    }

    /// setPageLength()
    pub fn set_page_length(&mut self, length: i64) {
        self.page_length = length;
    }

    /// getPageLength()
    pub fn get_page_length(&self) -> i64 {
        self.page_length
    }

    /// getResults(): `search`/`start` are the request's `Search` and `start` vars; the records the visitor
    /// can't view are taken out of the page (the total stays)
    pub fn get_results(&self, ds: &DataStore, search: Option<&str>, start: Option<&str>) -> Result<SearchResults, OrmError> {
        let keywords = process_keywords(search.unwrap_or(""));
        let keywords = add_stars_to_keywords(&keywords);
        let start = PhpValue::Str(start.unwrap_or("").to_string()).to_int().max(0);
        let boolean_search = keywords.contains(['"', '+', '-', '*']);
        let options = SearchOptions { sort_by: "\"Relevance\" DESC", boolean_search, ..Default::default() };
        let mut results = search_engine(ds, &self.classes_to_search, &keywords, start, self.page_length, &options)?;
        // filter by permission
        results.items.retain(|r| can_view(ds, r.class(), r.id()));
        Ok(results)
    }
}

/// `$result->canView()` of a search result
fn can_view(ds: &DataStore, class: &str, id: i64) -> bool {
    let file = framework::orm::data_object_schema::DataObjectSchema::ancestry(class).iter().any(|c| c == FILE_CLASS);
    if file {
        return assets::File::by_id(ds, id).is_some_and(|f| f.can_view(ds));
    }
    // SiteTree::canView(): Versioned::canView() (canViewVersioned() of the result) and the page's own
    let Some(page) = ds.page_by_id(id) else { return false };
    let Ok(Some(obj)) = framework::orm::data_object::DataObject::get_by_id(ds, class, id) else { return false };
    versioned::versioned::can_view_versioned(ds, &obj).unwrap_or(false) && ds.can_view(&page)
}

/// getResults(): the `and` / `not` operators as boolean mode `+` / `-`
fn process_keywords(keywords: &str) -> String {
    static RES: OnceLock<[Regex; 4]> = OnceLock::new();
    let res = RES.get_or_init(|| {
        [
            Regex::new(r#"(?i)()("[^()"]+")( and )("[^"()]+")()"#).unwrap(),
            Regex::new(r"(?i)(^| )([^() ]+)( and )([^ ()]+)( |$)").unwrap(),
            Regex::new(r#"(?i)(^| )(not )("[^"()]+")"#).unwrap(),
            Regex::new(r"(?i)(^| )(not )([^() ]+)( |$)").unwrap(),
        ]
    });
    let and = |c: &Captures| format!(" +{} +{} ", &c[2], &c[4]);
    let not = |c: &Captures| format!(" -{}", &c[3]);
    let k = res[0].replace_all(keywords, and).into_owned();
    let k = res[1].replace_all(&k, and).into_owned();
    let k = res[2].replace_all(&k, not).into_owned();
    res[3].replace_all(&k, not).into_owned()
}

/// addStarsToKeywords(): `*` after every word that isn't in a quoted phrase
pub fn add_stars_to_keywords(keywords: &str) -> String {
    let trimmed = keywords.trim_matches(|c| " \t\n\r\0\x0B".contains(c));
    if trimmed.is_empty() {
        return String::new();
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    let split: Vec<&str> = RE.get_or_init(|| Regex::new(" +").unwrap()).split(trimmed).collect();
    let mut words = vec![];
    let mut i = 0;
    while i < split.len() {
        let mut word = split[i].to_string();
        if word.starts_with('"') {
            loop {
                i += 1;
                if i >= split.len() {
                    break;
                }
                let sub = split[i];
                word.push(' ');
                word.push_str(sub);
                if sub.ends_with('"') {
                    break;
                }
            }
        } else {
            word.push('*');
        }
        words.push(word);
        i += 1;
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords() {
        assert_eq!(add_stars_to_keywords(&process_keywords("foo and bar")), "+foo* +bar*");
        assert_eq!(add_stars_to_keywords(&process_keywords("foo not bar")), "foo* -bar*");
        // a phrase after `+` is not seen as quoted (`$word[0] == '"'`)
        assert_eq!(add_stars_to_keywords(&process_keywords("\"a b\" and \"c d\"")), "+\"a* b\"* +\"c* d\"*");
        assert_eq!(add_stars_to_keywords("  "), "");
    }
}
