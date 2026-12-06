//! `SilverStripe\CMS\Search\SiteTreeSearchContext` – the SearchContext of SiteTree: the
//! `FilterClass` param selects a CMSSiteTreeFilter (CMSSiteTreeFilter_Search by default).

use framework::orm::data_list::DataList;
use framework::php_serialize::PhpValue;
use framework::search::search_context::{SearchContext, SearchableField};

use crate::controllers::cms_site_tree_filter;
use crate::controllers::cms_site_tree_filter_search;
use crate::model::site_tree::CLASS as SITE_TREE;

/// The PHP class name of SiteTreeSearchContext.
pub const CLASS: &str = "SilverStripe\\CMS\\Search\\SiteTreeSearchContext";

/// `SilverStripe\CMS\Search\SiteTreeSearchContext`
pub struct SiteTreeSearchContext {
    /// The SearchContext base.
    pub context: SearchContext,
}

impl SiteTreeSearchContext {
    /// SiteTree::getDefaultSearchContext(): scaffoldSearchFields() and defaultSearchFilters()
    pub fn default_for_site_tree() -> SiteTreeSearchContext {
        let specs = searchable_fields();
        let fields = specs.iter().map(|s| s.name.clone()).collect();
        let filters = SearchContext::default_search_filters(&specs);
        SiteTreeSearchContext { context: SearchContext::new(SITE_TREE, fields, filters, specs) }
    }

    /// getQuery(): with any param, the default FilterClass is CMSSiteTreeFilter_Search; the params
    /// keep their original values afterwards
    pub fn get_query(&mut self, search_params: Vec<(String, PhpValue)>, existing: Option<DataList>) -> Result<DataList, String> {
        let orig = search_params.clone();
        let mut params = search_params;
        let filter_class_empty = params.iter().find(|(k, _)| k == "FilterClass").is_none_or(|(_, v)| !v.truthy());
        if !params.is_empty() && filter_class_empty && self.context.fields.iter().any(|f| f == "FilterClass") {
            match params.iter_mut().find(|(k, _)| k == "FilterClass") {
                Some(e) => e.1 = PhpValue::str(cms_site_tree_filter_search::CLASS),
                None => params.push(("FilterClass".into(), PhpValue::str(cms_site_tree_filter_search::CLASS))),
            }
        }
        let error: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
        // individualFieldSearch(): FilterClass applies its CMSSiteTreeFilter
        let individual = |_c: &mut SearchContext, list: DataList, field: &str, phrase: &PhpValue| -> Option<DataList> {
            if field != "FilterClass" {
                return None;
            }
            // getQueryFilter(): a CMSSiteTreeFilter subclass
            match cms_site_tree_filter::by_class(&phrase.to_php_string()) {
                Some(f) => Some(f.get_filtered_pages(list)),
                None => {
                    *error.borrow_mut() = Some(format!("Invalid filter class passed: {}", phrase.to_php_string()));
                    Some(list)
                }
            }
        };
        let query = self.context.get_query(params, existing, Some(&individual));
        self.context.set_search_params(orig);
        match error.into_inner() {
            Some(e) => Err(e),
            None => Ok(query),
        }
    }
}

/// SiteTree::searchableFields(): FilterClass first, then searchable_fields
pub fn searchable_fields() -> Vec<SearchableField> {
    let spec = |name: &str, filter: &str, general: bool, field: &str, data_type: &str| SearchableField {
        name: name.into(),
        filter: Some(filter.into()),
        general,
        field: (!field.is_empty()).then(|| field.into()),
        data_type: (!data_type.is_empty()).then(|| data_type.into()),
        ..Default::default()
    };
    let mut last_edited = spec("LastEdited", "WithinRangeFilter", false, "SilverStripe\\Forms\\DateField", "SilverStripe\\ORM\\FieldType\\DBDatetime");
    // DBDatetime::getMinValue() / getMaxValue()
    last_edited.range_from_default = Some("0000-00-00 00:00:00".into());
    last_edited.range_to_default = Some("9999-12-31 23:59:59".into());
    vec![
        // 'filter' => '' (defaultSearchFilters() makes it a PartialMatchFilter)
        spec("FilterClass", "", false, "SilverStripe\\Forms\\DropdownField", ""),
        // DBClassName: DBEnum.default_search_filter_class
        spec("ClassName", "ExactMatchFilter", false, "", "SilverStripe\\ORM\\FieldType\\DBClassName"),
        last_edited,
        spec("Title", "PartialMatchFilter", true, "SilverStripe\\Forms\\HiddenField", "SilverStripe\\ORM\\FieldType\\DBVarchar"),
        spec("URLSegment", "PartialMatchFilter", true, "SilverStripe\\Forms\\HiddenField", "SilverStripe\\ORM\\FieldType\\DBVarchar"),
        spec("MenuTitle", "PartialMatchFilter", true, "SilverStripe\\Forms\\HiddenField", "SilverStripe\\ORM\\FieldType\\DBVarchar"),
        spec("Content", "PartialMatchFilter", true, "SilverStripe\\Forms\\HiddenField", "SilverStripe\\ORM\\FieldType\\DBHTMLText"),
    ]
}
