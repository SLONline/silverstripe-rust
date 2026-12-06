//! `SilverStripe\ORM\Search\SearchContext` – turns the search params of a form into filters on a
//! DataList: the general search field (`q`) across the searchable fields, and one filter per field.

use crate::orm::data_list::DataList;
use crate::orm::filters::search_filter::{self, SearchFilter};
use crate::php_serialize::PhpValue;
use crate::forms::date_field::DateField;
use crate::forms::dropdown_field::DropdownField;
use crate::forms::field_group::FieldGroup;
use crate::forms::field_list::FieldList;
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::hidden_field::HiddenField;
use crate::forms::text_field::TextField;
use crate::view::Engine;

/// One entry of DataObject::searchableFields()
#[derive(Clone, Debug, Default)]
pub struct SearchableField {
    /// The field name (the key of `searchableFields()`).
    pub name: String,
    /// the filter class (PartialMatchFilter when empty)
    pub filter: Option<String>,
    /// `general`: part of the general search (default true)
    pub general: bool,
    /// the form field class
    pub field: Option<String>,
    /// the DBField class of the field
    pub data_type: Option<String>,
    /// The label of the search field.
    pub title: String,
    /// `match_any`: the fields searched with OR for this one search value.
    pub match_any: Option<Vec<String>>,
    /// WithinRangeFilter defaults (DBField::getMinValue() / getMaxValue())
    pub range_from_default: Option<String>,
    /// The upper default of a WithinRangeFilter.
    pub range_to_default: Option<String>,
}

/// individualFieldSearch() of a subclass (SiteTreeSearchContext's FilterClass)
pub type IndividualFieldSearch<'a> = dyn Fn(&mut SearchContext, DataList, &str, &PhpValue) -> Option<DataList> + 'a;

/// `SilverStripe\ORM\Search\SearchContext`: the model class, its search fields and filters, and the search params.
pub struct SearchContext {
    /// The class of the records searched (`$modelClass`).
    pub model_class: String,
    /// the names of the search form fields (getSearchFields())
    pub fields: Vec<String>,
    /// The filters by field name (`$filters`).
    pub filters: Vec<(String, Box<dyn SearchFilter>)>,
    /// The params of the last search (`getSearchParams()`).
    pub search_params: Vec<(String, PhpValue)>,
    /// getSearchFieldsSpec()
    pub searchable_fields: Vec<SearchableField>,
    /// DataObject.general_search_field_name
    pub general_search_field_name: String,
    /// DataObject.general_search_field_filter
    pub general_search_field_filter: Option<String>,
    /// DataObject.general_search_split_terms
    pub general_search_split_terms: bool,
    within_range_fields_checked: Vec<String>,
    /// private array $additionalFieldSpecs
    additional_field_specs: Vec<SearchableField>,
}

/// The `$sort` of getQuery(): `false` (keep the list's sort), `null` (no sort) or a sort string
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SortArg<'a> {
    /// `false`: keep the list's sort.
    False,
    /// `null`: no sort.
    Null,
    /// A sort string such as `Title ASC`.
    Sort(&'a str),
}

/// The `$limit` of getQuery(): null / false (none), a length, or `['limit' => …, 'start' => …]`
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LimitArg {
    /// No limit.
    None,
    /// A length, from offset 0.
    Length(usize),
    /// `['limit' => …, 'start' => …]`.
    Array {
        /// The `limit` entry.
        limit: Option<usize>,
        /// The `start` entry (offset).
        start: Option<usize>,
    },
}

impl SearchContext {
    /// __construct($modelClass, $fields, $filters) with the model's search config
    pub fn new(model_class: &str, fields: Vec<String>, filters: Vec<(String, Box<dyn SearchFilter>)>, searchable_fields: Vec<SearchableField>) -> SearchContext {
        SearchContext {
            model_class: model_class.into(),
            fields,
            filters,
            search_params: vec![],
            searchable_fields,
            general_search_field_name: "q".into(),
            // DataObject's config; another model (ArrayData) has none
            general_search_field_filter: crate::orm::data_object_schema::DataObjectSchema::spec(model_class)
                .is_some()
                .then(|| "SilverStripe\\ORM\\Filters\\PartialMatchFilter".into()),
            general_search_split_terms: true,
            within_range_fields_checked: vec![],
            additional_field_specs: vec![],
        }
    }

    /// DataObject::defaultSearchFilters(): a filter per searchable field (PartialMatchFilter when
    /// the spec has none)
    pub fn default_search_filters(fields: &[SearchableField]) -> Vec<(String, Box<dyn SearchFilter>)> {
        fields
            .iter()
            .filter_map(|f| {
                let class = f.filter.as_deref().filter(|c| !c.is_empty()).unwrap_or("PartialMatchFilter");
                search_filter::create(class, &f.name).map(|x| (f.name.clone(), x))
            })
            .collect()
    }

    /// setSearchParams()
    pub fn set_search_params(&mut self, params: Vec<(String, PhpValue)>) {
        self.search_params = params;
    }

    /// getSearchParams()
    pub fn get_search_params(&self) -> &[(String, PhpValue)] {
        &self.search_params
    }

    /// getFilter($name)
    pub fn get_filter(&self, name: &str) -> Option<&dyn SearchFilter> {
        let range_base = strip_range_suffix(name);
        let find = |n: &str| self.filters.iter().find(|(k, _)| k == n).map(|(_, f)| f.as_ref());
        find(name).or_else(|| find(range_base))
    }

    fn has_field(&self, name: &str) -> bool {
        self.fields.iter().any(|f| f == name)
    }

    /// getQuery($searchParams) of an existing list (or the model's), with the default `$sort = false`
    /// and `$limit = null`. `individual` overrides individualFieldSearch() for a field (None = the default).
    pub fn get_query(&mut self, search_params: Vec<(String, PhpValue)>, existing: Option<DataList>, individual: Option<&IndividualFieldSearch<'_>>) -> DataList {
        match self.get_query_with(search_params, SortArg::False, LimitArg::None, existing, individual) {
            Ok(q) => q,
            Err(_) => DataList::create(&self.model_class),
        }
    }

    /// getQuery($searchParams, $sort = false, $limit = null, $existingQuery = null)
    pub fn get_query_with(
        &mut self,
        search_params: Vec<(String, PhpValue)>,
        sort: SortArg<'_>,
        limit: LimitArg,
        existing: Option<DataList>,
        individual: Option<&IndividualFieldSearch<'_>>,
    ) -> Result<DataList, String> {
        self.set_search_params(search_params);
        let query = self.prepare_query(sort, limit, existing)?;
        Ok(self.search(query, individual))
    }

    /// prepareQuery($sort, $limit, $existingQuery)
    fn prepare_query(&self, sort: SortArg<'_>, limit: LimitArg, existing: Option<DataList>) -> Result<DataList, String> {
        let mut query = match existing {
            Some(existing) => {
                if existing.data_class() != self.model_class {
                    return Err(format!(
                        "InvalidArgumentException: existingQuery's dataClass is {}, {} expected.",
                        existing.data_class(),
                        self.model_class
                    ));
                }
                existing
            }
            None => DataList::create(&self.model_class),
        };
        query = match limit {
            // `$query->limit($limit['limit'] ?? null, $limit['start'] ?? null)`: a null offset is a TypeError
            LimitArg::Array { start: None, .. } => {
                return Err("TypeError: SilverStripe\\ORM\\DataList::limit(): Argument #2 ($offset) must be of type int, null given".into());
            }
            LimitArg::Array { limit, start: Some(start) } => query.limit_offset(limit, start),
            LimitArg::Length(l) => query.limit_offset(Some(l), 0),
            LimitArg::None => query.limit_offset(None, 0),
        };
        match sort {
            SortArg::False => {}
            // sort(null): no sort
            SortArg::Null => query = query.without_sort(),
            SortArg::Sort(s) if s.is_empty() || s == "0" => {}
            SortArg::Sort(s) => query = crate::search::basic_search_context::BasicSearchList::sort_by(query, s),
        }
        Ok(query)
    }

    /// getResults($searchParams, $sort = false, $limit = null): the params without the empty ones
    pub fn get_results(&mut self, search_params: Vec<(String, PhpValue)>, sort: SortArg<'_>, limit: LimitArg) -> Result<DataList, String> {
        let search_params = search_params.into_iter().filter(|(_, v)| Self::clear_empty_search_fields(v)).collect();
        // getQuery actually returns a DataList
        self.get_query_with(search_params, sort, limit, None, None)
    }

    /// getFilters()
    pub fn get_filters(&self) -> &[(String, Box<dyn SearchFilter>)] {
        &self.filters
    }

    /// setFilters($filters)
    pub fn set_filters(&mut self, filters: Vec<(String, Box<dyn SearchFilter>)>) {
        self.filters = filters;
    }

    /// addFilter($filter): keyed by getFullName()
    pub fn add_filter(&mut self, filter: Box<dyn SearchFilter>) {
        let name = filter.name().to_string();
        match self.filters.iter_mut().find(|(k, _)| *k == name) {
            Some(slot) => slot.1 = filter,
            None => self.filters.push((name, filter)),
        }
    }

    /// removeFilterByName($name)
    pub fn remove_filter_by_name(&mut self, name: &str) {
        self.filters.retain(|(k, _)| k != name);
    }

    /// getFields(): the names of the search form fields
    pub fn get_fields(&self) -> &[String] {
        &self.fields
    }

    /// setFields($fields)
    pub fn set_fields(&mut self, fields: Vec<String>) {
        self.fields = fields;
    }

    /// addField($field)
    pub fn add_field(&mut self, field: &str) {
        self.fields.push(field.into());
    }

    /// removeFieldByName($fieldName)
    pub fn remove_field_by_name(&mut self, field_name: &str) {
        self.fields.retain(|f| f != field_name);
    }

    /// getSearchFieldsSpec(): searchableFields() of the model, then the additional specs (array_merge by name)
    pub fn get_search_fields_spec(&self) -> Vec<SearchableField> {
        let mut specs = self.searchable_fields.clone();
        for spec in &self.additional_field_specs {
            match specs.iter_mut().find(|s| s.name == spec.name) {
                Some(slot) => *slot = spec.clone(),
                None => specs.push(spec.clone()),
            }
        }
        specs
    }

    /// getAdditionalFieldSpecs()
    pub fn get_additional_field_specs(&self) -> &[SearchableField] {
        &self.additional_field_specs
    }

    /// addAdditionalFieldSpecs($specs)
    pub fn add_additional_field_specs(&mut self, specs: Vec<SearchableField>) -> &mut Self {
        for spec in specs {
            match self.additional_field_specs.iter_mut().find(|s| s.name == spec.name) {
                Some(slot) => *slot = spec,
                None => self.additional_field_specs.push(spec),
            }
        }
        self
    }

    /// setAdditionalFieldSpecs($specs)
    pub fn set_additional_field_specs(&mut self, specs: Vec<SearchableField>) -> &mut Self {
        self.additional_field_specs = specs;
        self
    }

    /// getModelClass()
    pub fn get_model_class(&self) -> &str {
        &self.model_class
    }

    /// getSummary(): `Field` (the title of the form field) and `Value` of each applied search param;
    /// `form_fields` are the search form fields ($this->fields)
    pub fn get_summary(&self, form_fields: &FieldList) -> Vec<(PhpValue, PhpValue)> {
        let mut list = vec![];
        for (search_field, search_value) in &self.search_params {
            if !search_value.truthy() {
                continue;
            }
            let Some(filter) = self.get_filter(search_field) else { continue };
            let Some(field) = form_fields.field_by_name(&filter.name().to_string()) else { continue };
            let field = field.borrow();
            let mut search_value = search_value.clone();
            // For dropdowns, checkboxes, etc, get the value that was presented to the user
            if field.is_a(crate::forms::select_field::SELECT_FIELD) {
                if let Some(d) = field.downcast_ref::<DropdownField>() {
                    if let Some(v) = d.single_select_field.select_field.source.get(&search_value.to_php_string()) {
                        search_value = v.clone();
                    }
                }
            } else if field.is_a("SilverStripe\\Forms\\CheckboxField") {
                // For checkboxes, it suffices to simply include the field in the list, since it's binary
                search_value = PhpValue::Null;
            }
            list.push((field.title(), search_value));
        }
        list
    }

    /// search()
    fn search(&mut self, mut query: DataList, individual: Option<&IndividualFieldSearch<'_>>) -> DataList {
        self.within_range_fields_checked.clear();
        let searchable_fields = self.get_search_fields_spec();
        let model_specs = std::mem::replace(&mut self.searchable_fields, searchable_fields);
        for (field, phrase) in self.search_params.clone() {
            let field = field.replace("__", ".");
            if !field.is_empty() && field == self.general_search_field_name {
                query = self.general_field_search(query, &phrase);
            } else {
                if let Some(f) = individual {
                    if let Some(q) = f(self, query.clone(), &field, &phrase) {
                        query = q;
                        continue;
                    }
                }
                query = self.individual_field_search(query, &field, &phrase);
            }
        }
        self.searchable_fields = model_specs;
        query
    }

    /// generalSearchAcrossFields(): the predicates of one term, one per general field with a form field
    fn general_search_across_fields(&self, list: &mut DataList, phrase: &PhpValue) -> Vec<(String, Vec<PhpValue>)> {
        let mut out = vec![];
        for spec in &self.searchable_fields {
            let form_field_name = spec.name.replace('.', "__");
            if !spec.general || !self.has_field(&form_field_name) {
                continue;
            }
            // getGeneralSearchFilter()
            let filter = match &self.general_search_field_filter {
                Some(class) => search_filter::create(class, &spec.name),
                None => self.get_filter(&spec.name).map(|f| f.create(&spec.name)),
            };
            let Some(mut filter) = filter else { continue };
            filter.set_value(phrase.clone());
            out.extend(self.apply_filter(filter.as_ref(), list, spec));
        }
        out
    }

    /// generalFieldSearch(): every term (split on spaces) must match one of the general fields
    fn general_field_search(&self, list: DataList, phrase: &PhpValue) -> DataList {
        // the filters join their relations into the list
        let list = std::cell::RefCell::new(list);
        let group = |preds: Vec<(String, Vec<PhpValue>)>, glue: &str| -> Option<(String, Vec<PhpValue>)> {
            if preds.is_empty() {
                return None;
            }
            let sql: Vec<String> = preds.iter().map(|(p, _)| format!("({p})")).collect();
            Some((sql.join(glue), preds.into_iter().flat_map(|(_, v)| v).collect()))
        };
        let term_group = |phrase: &str| {
            // a conjunctive group of a disjunctive group per term
            let terms: Vec<(String, Vec<PhpValue>)> = phrase
                .split(' ')
                .filter_map(|t| group(self.general_search_across_fields(&mut list.borrow_mut(), &PhpValue::str(t)), " OR "))
                .collect();
            group(terms, " AND ")
        };
        let predicate = if self.general_search_split_terms {
            match phrase {
                PhpValue::Array(a) => group(a.iter().filter_map(|(_, p)| term_group(&p.to_php_string())).collect(), " OR "),
                p => term_group(&p.to_php_string()),
            }
        } else {
            group(self.general_search_across_fields(&mut list.borrow_mut(), phrase), " OR ")
        };
        let list = list.into_inner();
        match predicate {
            Some((sql, params)) => list.where_(&sql, params),
            None => list,
        }
    }

    /// individualFieldSearch()
    pub fn individual_field_search(&mut self, list: DataList, field: &str, phrase: &PhpValue) -> DataList {
        let Some(filter) = self.get_filter(field) else { return list };
        let mut filter = filter.create(filter.name());
        let spec;
        if filter.class() == crate::orm::filters::within_range_filter::CLASS {
            // the "from" and "to" values of the field
            let base = strip_range_suffix(field).to_string();
            if self.within_range_fields_checked.contains(&base) {
                return list;
            }
            spec = self.searchable_fields.iter().find(|s| s.name == base).cloned().unwrap_or_default();
            let param = |k: &str| self.search_params.iter().find(|(n, _)| n == k).map(|(_, v)| v.to_php_string());
            let mut from = param(&format!("{base}_SearchFrom")).or(spec.range_from_default.clone()).unwrap_or_default();
            let mut to = param(&format!("{base}_SearchTo")).or(spec.range_to_default.clone()).unwrap_or_default();
            // a DateField for a DBDatetime: the start and the end of the day
            if spec.data_type.as_deref().is_some_and(|d| d.ends_with("DBDatetime")) && spec.field.as_deref().is_some_and(|f| f.ends_with("DateField")) {
                if Some(&from) != spec.range_from_default.as_ref() {
                    from.push_str(" 00:00:00");
                }
                if Some(&to) != spec.range_to_default.as_ref() {
                    to.push_str(" 23:59:59");
                }
            }
            filter.set_min(PhpValue::Str(from));
            filter.set_max(PhpValue::Str(to));
            self.within_range_fields_checked.push(base);
        } else {
            filter.set_value(phrase.clone());
            spec = self.searchable_fields.iter().find(|s| s.name == field).cloned().unwrap_or_default();
        }
        let mut list = list;
        match self.apply_filter(filter.as_ref(), &mut list, &spec).into_iter().next() {
            Some((sql, params)) => list.where_(&sql, params),
            None => list,
        }
    }

    /// applyFilter(): the predicate of the filter (match_any: a filter per field, joined with OR)
    fn apply_filter(&self, filter: &dyn SearchFilter, list: &mut DataList, spec: &SearchableField) -> Option<(String, Vec<PhpValue>)> {
        if filter.is_empty() {
            return None;
        }
        if let Some(fields) = &spec.match_any {
            let mut sql = vec![];
            let mut params = vec![];
            for f in fields {
                let mut sub = filter.create(f);
                sub.set_min(filter.get_min());
                sub.set_max(filter.get_max());
                if let Some((p, v)) = sub.predicate(list) {
                    sql.push(format!("({p})"));
                    params.extend(v);
                }
            }
            return (!sql.is_empty()).then(|| (sql.join(" OR "), params));
        }
        filter.predicate(list)
    }

    /// clearEmptySearchFields(): `$value != ''`
    pub fn clear_empty_search_fields(value: &PhpValue) -> bool {
        match value {
            PhpValue::Null => false,
            PhpValue::Str(s) => !s.is_empty(),
            PhpValue::Bool(b) => *b,
            PhpValue::Array(a) => !a.is_empty(),
            _ => true,
        }
    }
}

/// `preg_replace('/_Search(From|To)$/', '', $name)`
fn strip_range_suffix(name: &str) -> &str {
    name.strip_suffix("_SearchFrom").or_else(|| name.strip_suffix("_SearchTo")).unwrap_or(name)
}

// DataObject::scaffoldSearchFields(): the search form fields (SearchContext::getSearchFields())
// Rust has no runtime DataObject schema to scaffold from: the owner of the list describes each searchable
// field as a `SearchFieldSpec`, in searchableFields() order.

/// The PHP class name `SilverStripe\ORM\Search\SearchContext`.
pub const SEARCH_CONTEXT_CLASS: &str = "SilverStripe\\ORM\\Search\\SearchContext";
const DATA_OBJECT: &str = "SilverStripe\\ORM\\DataObject";

/// The form field of one searchable field
#[derive(Clone, Debug)]
pub enum SearchFieldKind {
    /// DBVarchar / DBText::scaffoldSearchField(): TextField with the column size as maxlength
    Text {
        /// The `maxlength` (the column size), if any.
        max_length: Option<i64>,
    },
    /// `'field' => HiddenField::class`
    Hidden,
    /// DBEnum / DBClassName: DropdownField with "Any" as the empty string (value => title)
    Dropdown {
        /// The options as (value, title) pairs.
        source: Vec<(String, String)>,
    },
    /// a DateField with WithinRangeFilter: WithinRangeFilter::convertToRangeField()
    DateRange,
}

/// One entry of searchableFields(): its name, `title` and form field
#[derive(Clone, Debug)]
pub struct SearchFieldSpec {
    /// The field name.
    pub name: String,
    /// The field label (`title`).
    pub title: String,
    /// The form field to scaffold.
    pub kind: SearchFieldKind,
}

impl SearchFieldSpec {
    /// A spec from a name, title and kind.
    pub fn new(name: &str, title: &str, kind: SearchFieldKind) -> SearchFieldSpec {
        SearchFieldSpec { name: name.into(), title: title.into(), kind }
    }
}

/// WithinRangeFilter::convertToRangeField(): the field split into `<name>_SearchFrom` / `<name>_SearchTo`
/// in a FieldGroup with the original title
pub fn convert_to_range_field(name: &str, title: &str, engine: &Engine) -> FieldRc {
    let from = DateField::new(&format!("{name}_SearchFrom"), Some(PhpValue::Str(engine.translate(&format!("{DATA_OBJECT}.FILTER_WITHINRANGE_FROM"), "From"))), PhpValue::Null);
    let to = DateField::new(&format!("{name}_SearchTo"), Some(PhpValue::Str(engine.translate(&format!("{DATA_OBJECT}.FILTER_WITHINRANGE_TO"), "To"))), PhpValue::Null);
    let mut group = FieldGroup::new(Some(title), vec![rc(from), rc(to)]);
    group.composite_field.form_field.name = name.into();
    group.composite_field.form_field.add_extra_class("fieldgroup--fill-width");
    rc(group)
}

/// scaffoldSingleSearchField() + setTitle($spec['title']) (relation names `a.b` become `a__b`)
fn scaffold_field(spec: &SearchFieldSpec, engine: &Engine) -> FieldRc {
    let name = spec.name.replace('.', "__");
    let title = Some(PhpValue::Str(spec.title.clone()));
    match &spec.kind {
        // the DBField of the singleton (relObject()) scaffolds with its empty value
        SearchFieldKind::Text { max_length } => rc(TextField::new(&name, title, PhpValue::str(""), *max_length)),
        SearchFieldKind::Hidden => rc(HiddenField::new(&name, title, PhpValue::Null)),
        SearchFieldKind::Dropdown { source } => {
            let source = PhpValue::assoc(source.iter().map(|(k, v)| (k.as_str(), PhpValue::Str(v.clone()))).collect());
            let mut f = DropdownField::new(&name, title, source, PhpValue::Null);
            f.single_select_field.set_empty_string(&engine.translate("SilverStripe\\ORM\\FieldType\\DBEnum.ANY", "Any"));
            rc(f)
        }
        SearchFieldKind::DateRange => convert_to_range_field(&name, &spec.title, engine),
    }
}

/// SearchContext::getSearchFields() = DataObject::scaffoldSearchFields(): the scaffolded fields, then the
/// general search field (a HiddenField "General Search") in front when there is any field to search on
pub fn get_search_fields(specs: &[SearchFieldSpec], general_search_field: &str, engine: &Engine) -> FieldList {
    let mut fields: Vec<FieldRc> = specs.iter().map(|s| scaffold_field(s, engine)).collect();
    if !general_search_field.is_empty() && !fields.is_empty() {
        let title = engine.translate(&format!("{DATA_OBJECT}.GENERALSEARCH"), "General Search");
        fields.insert(0, rc(HiddenField::new(general_search_field, Some(PhpValue::Str(title)), PhpValue::Null)));
    }
    FieldList::new(fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::checkbox_field::CheckboxField;

    #[test]
    fn summary_and_filters() {
        let specs = vec![
            SearchableField { name: "Kind".into(), filter: Some("ExactMatchFilter".into()), general: false, ..Default::default() },
            SearchableField { name: "Title".into(), general: true, ..Default::default() },
            SearchableField { name: "Flag".into(), filter: Some("ExactMatchFilter".into()), general: false, ..Default::default() },
        ];
        let filters = SearchContext::default_search_filters(&specs);
        let mut ctx = SearchContext::new("Some\\Model", vec!["Kind".into(), "Title".into(), "Flag".into()], filters, specs);
        assert_eq!(ctx.get_filter("Title").map(|f| f.class()), Some(crate::orm::filters::partial_match_filter::CLASS));
        ctx.set_search_params(vec![
            ("Kind".into(), PhpValue::str("a")),
            ("Title".into(), PhpValue::str("x")),
            ("Flag".into(), PhpValue::str("1")),
            ("Empty".into(), PhpValue::str("")),
            ("Nope".into(), PhpValue::str("z")),
        ]);
        let fields = FieldList::new(vec![
            rc(DropdownField::new("Kind", Some(PhpValue::str("Kind of")), PhpValue::assoc(vec![("a", PhpValue::str("Alpha"))]), PhpValue::Null)),
            rc(TextField::new("Title", None, PhpValue::str(""), None)),
            rc(CheckboxField::new("Flag", Some(PhpValue::str("Flagged")), PhpValue::Null)),
        ]);
        assert_eq!(
            ctx.get_summary(&fields),
            vec![
                (PhpValue::str("Kind of"), PhpValue::str("Alpha")),
                (PhpValue::str("Title"), PhpValue::str("x")),
                (PhpValue::str("Flagged"), PhpValue::Null),
            ]
        );
        ctx.remove_filter_by_name("Kind");
        assert!(ctx.get_filter("Kind").is_none());
        ctx.add_additional_field_specs(vec![SearchableField { name: "Title".into(), general: false, ..Default::default() }]);
        assert!(!ctx.get_search_fields_spec().iter().find(|s| s.name == "Title").unwrap().general);
        assert!(SearchContext::new("SilverStripe\\Model\\ArrayData", vec![], vec![], vec![]).general_search_field_filter.is_none());
    }
}
