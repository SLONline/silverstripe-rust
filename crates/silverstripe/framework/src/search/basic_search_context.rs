//! `SilverStripe\ORM\Search\BasicSearchContext` – a SearchContext for any SS_List: the search params become
//! `Field:Filter:modifiers` arguments of the list's filter() / filterAny() instead of SQL predicates.
//!
//! The list is anything implementing [`BasicSearchList`] (DataList here).

use crate::core::class_info::ClassInfo;
use crate::orm::data_list::DataList;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::filters::search_filter::{self, SearchFilter};
use crate::php_serialize::PhpValue;
use crate::model::list::array_list::ArrayList;
use crate::search::search_context::{LimitArg, SearchContext};
use crate::view::render::Renderer;

/// BasicSearchContext.general_search_field_name
pub const GENERAL_SEARCH_FIELD_NAME: &str = "q";

/// the SS_List methods getQuery() calls
pub trait BasicSearchList: Sized {
    /// the list's class (for its errors)
    const CLASS: &'static str;
    /// `filter()` with (`field[:filter[:modifier]]`, value) pairs.
    fn filter(self, filters: &[(String, PhpValue)]) -> Result<Self, String>;
    /// `filterAny()` with (`field[:filter[:modifier]]`, value) pairs.
    fn filter_any(self, filters: &[(String, PhpValue)]) -> Result<Self, String>;
    /// sort($sort) with a `Field [DIR], …` string
    fn sort_by(self, sort: &str) -> Self;
    /// limit($length, $offset)
    fn limit(self, length: Option<usize>, offset: usize) -> Result<Self, String>;
}

impl BasicSearchList for DataList {
    const CLASS: &'static str = "SilverStripe\\ORM\\DataList";
    fn filter(self, filters: &[(String, PhpValue)]) -> Result<Self, String> {
        let f: Vec<(&str, PhpValue)> = filters.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        self.filter_by(&f)
    }
    fn filter_any(self, filters: &[(String, PhpValue)]) -> Result<Self, String> {
        let f: Vec<(&str, PhpValue)> = filters.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        self.filter_any_by(&f)
    }
    fn sort_by(self, sort: &str) -> Self {
        let mut l = self.without_sort();
        for part in sort.split(',') {
            let mut it = part.split_whitespace();
            if let Some(f) = it.next() {
                l = l.sort(f.trim_matches('"'), it.next().unwrap_or("ASC"));
            }
        }
        l
    }
    fn limit(self, length: Option<usize>, offset: usize) -> Result<Self, String> {
        Ok(self.limit_offset(length, offset))
    }
}

/// An ArrayList with the renderer its filter() / sort() read the items through
pub struct ArraySearchList<'a, 'r> {
    /// The list searched.
    pub list: ArrayList,
    /// The renderer its items' fields are read through.
    pub r: &'a Renderer<'r>,
}

impl BasicSearchList for ArraySearchList<'_, '_> {
    const CLASS: &'static str = "SilverStripe\\Model\\List\\ArrayList";
    fn filter(self, filters: &[(String, PhpValue)]) -> Result<Self, String> {
        Ok(ArraySearchList { list: self.list.filter_or_exclude(filters, true, false, self.r)?, r: self.r })
    }
    fn filter_any(self, filters: &[(String, PhpValue)]) -> Result<Self, String> {
        Ok(ArraySearchList { list: self.list.filter_or_exclude(filters, true, true, self.r)?, r: self.r })
    }
    fn sort_by(self, sort: &str) -> Self {
        match self.list.sort(&[(sort.to_string(), None)], self.r) {
            Ok(list) => ArraySearchList { list, r: self.r },
            Err(_) => self,
        }
    }
    fn limit(self, length: Option<usize>, offset: usize) -> Result<Self, String> {
        Ok(ArraySearchList { list: self.list.limit(length.map(|l| l as i64), offset as i64)?, r: self.r })
    }
}

/// `SilverStripe\ORM\Search\BasicSearchContext`: a `SearchContext` that searches any `BasicSearchList` (a DataList or an ArrayList).
pub struct BasicSearchContext {
    /// The wrapped `SearchContext` (the PHP parent class part).
    pub context: SearchContext,
}

impl BasicSearchContext {
    /// Wraps a `SearchContext`.
    pub fn new(context: SearchContext) -> Self {
        BasicSearchContext { context }
    }

    /// getQuery($searchParams, $sort, $limit, $existingQuery): the existing list filtered by the params
    /// (an InvalidArgumentException without a list)
    pub fn get_query<L: BasicSearchList>(&mut self, search_params: Vec<(String, PhpValue)>, sort: Option<&str>, limit: LimitArg, existing_query: Option<L>) -> Result<L, String> {
        let Some(existing_query) = existing_query else {
            return Err("InvalidArgumentException: getQuery requires a pre-existing SS_List list to be passed as $existingQuery.".into());
        };
        let mut search_params = self.apply_search_filters(self.normalise_search_params(search_params));
        let mut result = self.apply_general_search_field(&mut search_params, existing_query)?;
        // Filter the list by the requested filters.
        if !search_params.is_empty() {
            result = result.filter(&search_params)?;
        }
        // Only sort if a sort value is provided - sort by "false" just means use the existing sort.
        if let Some(s) = sort.filter(|s| !s.is_empty() && *s != "0") {
            result = result.sort_by(s);
        }
        // Limit must be last so that ArrayList results don't have an applied limit before they can be filtered/sorted.
        match limit {
            LimitArg::Array { start: None, .. } => {
                Err(format!("TypeError: {}::limit(): Argument #2 ($offset) must be of type int, null given", L::CLASS))
            }
            LimitArg::Array { limit, start: Some(start) } => result.limit(limit, start),
            LimitArg::Length(l) => result.limit(Some(l), 0),
            LimitArg::None => result.limit(None, 0),
        }
    }

    /// normaliseSearchParams(): the non-empty params, `__` in names as `.`
    fn normalise_search_params(&self, search_params: Vec<(String, PhpValue)>) -> Vec<(String, PhpValue)> {
        let mut out: Vec<(String, PhpValue)> = vec![];
        for (field, term) in search_params {
            if SearchContext::clear_empty_search_fields(&term) {
                let key = field.replace("__", ".");
                out.retain(|(k, _)| *k != key);
                out.push((key, term));
            }
        }
        out
    }

    /// applySearchFilters(): `Field:FilterTerm` keys (the general search field as it is)
    fn apply_search_filters(&mut self, search_params: Vec<(String, PhpValue)>) -> Vec<(String, PhpValue)> {
        self.context.set_search_params(search_params.clone());
        search_params
            .into_iter()
            .map(|(name, term)| {
                if name == GENERAL_SEARCH_FIELD_NAME {
                    return (name, term);
                }
                let filter_term = self.get_filter_term(&name);
                (format!("{name}:{filter_term}"), term)
            })
            .collect()
    }

    /// applyGeneralSearchField(): the general search term across the general fields with filterAny()
    fn apply_general_search_field<L: BasicSearchList>(&self, search_params: &mut Vec<(String, PhpValue)>, existing_query: L) -> Result<L, String> {
        let Some(i) = search_params.iter().position(|(k, _)| k == GENERAL_SEARCH_FIELD_NAME) else {
            return Ok(existing_query);
        };
        let mut search_term = search_params[i].1.clone();
        if self.context.general_search_split_terms {
            search_term = PhpValue::list(search_term.to_php_string().split(' ').map(PhpValue::str).collect());
        }
        let mut general_filter: Vec<(String, PhpValue)> = vec![];
        for field_name in &self.context.fields {
            if field_name == GENERAL_SEARCH_FIELD_NAME || !self.get_can_general_search(field_name) {
                continue;
            }
            let filter_term = self.get_general_search_filter_term(field_name);
            general_filter.push((format!("{field_name}:{filter_term}"), search_term.clone()));
        }
        let result = existing_query.filter_any(&general_filter)?;
        search_params.remove(i);
        Ok(result)
    }

    /// getCanGeneralSearch(): a searchable field whose spec doesn't exclude it (any field of arbitrary data)
    fn get_can_general_search(&self, field_name: &str) -> bool {
        let fields = self.context.get_search_fields_spec();
        // Allowed if we're dealing with arbitrary data (no DataObject with searchableFields())
        if fields.is_empty() && DataObjectSchema::spec(&self.context.model_class).is_none() {
            return true;
        }
        fields.iter().find(|f| f.name == field_name).is_some_and(|f| f.general)
    }

    /// getGeneralSearchFilterTerm(): the model's general_search_field_filter, '' for the field's own filter,
    /// else `PartialMatch:nocase`
    fn get_general_search_filter_term(&self, field_name: &str) -> String {
        match self.context.general_search_field_filter.as_deref() {
            Some("") => self.get_filter_term(field_name),
            Some(class) => match search_filter::create(class, field_name) {
                Some(f) => Self::get_term_from_filter(f.as_ref()),
                None => format!("{}", short_filter_name(class)),
            },
            None => "PartialMatch:nocase".into(),
        }
    }

    /// getFilterTerm(): the term of the field's filter (PartialMatchFilter when none)
    fn get_filter_term(&self, field_name: &str) -> String {
        match self.context.get_filter(field_name) {
            Some(f) => Self::get_term_from_filter(f),
            None => Self::get_term_from_filter(search_filter::create("PartialMatchFilter", field_name).expect("PartialMatchFilter").as_ref()),
        }
    }

    /// getTermFromFilter(): the short class name without `Filter`, then `:modifier` for each modifier
    fn get_term_from_filter(filter: &dyn SearchFilter) -> String {
        let mut term = short_filter_name(filter.class());
        for m in filter.get_modifiers() {
            term.push(':');
            term.push_str(&m);
        }
        term
    }
}

/// `preg_replace('/Filter$/', '', ClassInfo::shortName($filter))`
fn short_filter_name(class: &str) -> String {
    let short = ClassInfo::short_name(class);
    short.strip_suffix("Filter").map(String::from).unwrap_or(short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_terms() {
        assert_eq!(short_filter_name("SilverStripe\\ORM\\Filters\\PartialMatchFilter"), "PartialMatch");
        let f = search_filter::create_search_filter("Title:StartsWith:nocase", PhpValue::str("x")).unwrap();
        assert_eq!(BasicSearchContext::get_term_from_filter(&f), "StartsWith:nocase");
    }
}
