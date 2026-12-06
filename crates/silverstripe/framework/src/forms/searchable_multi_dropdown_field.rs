//! `SilverStripe\Forms\SearchableMultiDropdownField` – a MultiSelectField over a DataList with the React
//! SearchableDropdownField (SearchableDropdownTrait).
//!
//! The framework forms have no ORM access: the source DataList goes through [`SearchableDropdownSource`], which
//! the owner of the field provides. A relation value is given as a list of IDs (`$value->column('ID')`).
//!
//! Not ported: the `search` action (getOptionsForSearchRequest() and the SearchContext), saveInto().

use std::rc::Rc;

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::searchable_lookup_field::SearchableLookupField;
use super::multi_select_field::{self, MultiSelect, MultiSelectField, MULTI_SELECT_FIELD};
use super::select_field::{self, SELECT_FIELD};
use crate::control::Response;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\SearchableMultiDropdownField`.
pub const SEARCHABLE_MULTI_DROPDOWN_FIELD: &str = "SilverStripe\\Forms\\SearchableMultiDropdownField";
const ANCESTRY: &[&str] = &[SEARCHABLE_MULTI_DROPDOWN_FIELD, MULTI_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// The source DataList of the field
pub trait SearchableDropdownSource {
    /// the records of the list: `[ID, $item->$labelField]` in the list's order
    fn items(&self, label_field: &str) -> Vec<(i64, PhpValue)>;
    /// `$sourceList->filterAny(['ID' => $ids])`
    fn by_ids(&self, ids: &[i64], label_field: &str) -> Vec<(i64, PhpValue)>;
    /// getOptionsForSearchRequest(): `getSearchContext()->getQuery([$key => $term], $sort, $limit)` of the
    /// list's data class (the default search context: not filtered like the source list), `[ID, label]`
    fn search(&self, _term: &str, _label_field: &str, _limit: i64) -> Vec<(i64, PhpValue)> {
        vec![]
    }
}

/// SearchableDropdownTrait::_t() texts of getPlaceholder()
#[derive(Clone)]
pub struct PlaceholderTexts {
    /// `SELECT_OR_TYPE_TO_SEARCH`: "Select or type to search...".
    pub select_or_type_to_search: String,
    /// `TYPE_TO_SEARCH`: "Type to search...".
    pub type_to_search: String,
    /// `SELECT`: "Select...".
    pub select: String,
}

impl PlaceholderTexts {
    /// Translates the three texts with `t`.
    pub fn new(t: &Translator) -> PlaceholderTexts {
        let k = "SilverStripe\\Forms\\SearchableDropdownTrait";
        PlaceholderTexts {
            select_or_type_to_search: t.t(&format!("{k}.SELECT_OR_TYPE_TO_SEARCH"), "Select or type to search...", &[]),
            type_to_search: t.t(&format!("{k}.TYPE_TO_SEARCH"), "Type to search...", &[]),
            select: t.t(&format!("{k}.SELECT"), "Select...", &[]),
        }
    }
}

/// `SearchableMultiDropdownField`: a MultiSelectField over a DataList with the React SearchableDropdownField
/// (SearchableDropdownTrait).
#[derive(Clone)]
pub struct SearchableMultiDropdownField {
    /// The parent class part (`MultiSelectField`); PHP inheritance is modelled by embedding.
    pub multi_select_field: MultiSelectField,
    /// SearchableDropdownTrait `$sourceList`: the DataList the options come from.
    pub source_list: Option<Rc<dyn SearchableDropdownSource>>,
    /// SearchableDropdownTrait `$isClearable` (default true).
    pub is_clearable: bool,
    /// SearchableDropdownTrait `$isLazyLoaded`: options are fetched by the `search` action.
    pub is_lazy_loaded: bool,
    /// SearchableDropdownTrait `$isMultiple`: several values can be selected.
    pub is_multiple: bool,
    /// SearchableDropdownTrait `$isSearchable` (default true).
    pub is_searchable: bool,
    /// SearchableDropdownTrait `$lazyLoadLimit`: the maximum number of lazy-loaded options (default 100).
    pub lazy_load_limit: i64,
    /// SearchableDropdownTrait `$placeholder` (empty: see `use_dynamic_placeholder`).
    pub placeholder: String,
    /// SearchableDropdownTrait `$useDynamicPlaceholder`: derive the placeholder from the searchable/lazy-load
    /// settings (default true).
    pub use_dynamic_placeholder: bool,
    /// SearchableDropdownTrait `$labelField`: the field of the records shown as option label (default `Title`).
    pub label_field: String,
    /// the relation's setByIDList() (None: saveInto() is not ported for the record)
    pub save_relation: Option<form_field::SaveRelation>,
    /// The translated placeholder texts.
    pub texts: PlaceholderTexts,
}

impl SearchableMultiDropdownField {
    /// SearchableMultiDropdownField::__construct($name, $title = null, ?DataList $source = null, $value = null,
    /// $labelField = 'Title')
    pub fn new(
        t: &Translator,
        name: &str,
        title: Option<PhpValue>,
        source: Option<Rc<dyn SearchableDropdownSource>>,
        value: PhpValue,
        label_field: &str,
    ) -> SearchableMultiDropdownField {
        let mut msf = MultiSelectField::parent(name, title, PhpValue::arr());
        msf.select_field.form_field.schema_component = Some("SearchableDropdownField".into());
        let mut f = SearchableMultiDropdownField {
            multi_select_field: msf,
            source_list: source,
            is_clearable: true,
            is_lazy_loaded: false,
            is_multiple: false,
            is_searchable: true,
            lazy_load_limit: 100,
            placeholder: String::new(),
            use_dynamic_placeholder: true,
            label_field: label_field.into(),
            save_relation: None,
            texts: PlaceholderTexts::new(t),
        };
        if !value.is_null() {
            f.set_value(value);
        }
        f.multi_select_field.select_field.form_field.add_extra_class("ss-searchable-dropdown-field");
        f.is_multiple = true;
        f
    }

    /// setIsLazyLoaded()
    pub fn set_is_lazy_loaded(&mut self, is_lazy_loaded: bool) {
        self.is_lazy_loaded = is_lazy_loaded;
        if is_lazy_loaded {
            self.is_searchable = true;
        }
    }

    /// getPlaceholder() (a MultiSelectField has no getEmptyString())
    pub fn get_placeholder(&self) -> String {
        if !self.placeholder.is_empty() {
            return self.placeholder.clone();
        }
        if self.use_dynamic_placeholder {
            if self.is_searchable {
                if !self.is_lazy_loaded {
                    return self.texts.select_or_type_to_search.clone();
                }
                return self.texts.type_to_search.clone();
            }
            return self.texts.select.clone();
        }
        String::new()
    }

    /// SearchableDropdownTrait::getValueArray()
    pub fn get_value_array_ids(&self) -> Vec<i64> {
        let value = self.get_formatted_value();
        if !value.truthy() {
            return vec![];
        }
        if value.is_array() {
            if let Some(v) = value.get("value") {
                let v = php_intval(v);
                return if v != 0 { vec![v] } else { vec![] };
            }
            let items = value.values();
            if items.first().is_some_and(|f| f.is_array() && f.has_key("value")) {
                return items.iter().map(|i| i.get("value").map(php_intval).unwrap_or(0)).filter(|v| *v != 0).collect();
            }
            return items.iter().filter(|v| v.truthy()).map(php_intval).collect();
        }
        let s = value.to_php_string();
        if matches!(value, PhpValue::Str(_) | PhpValue::Int(_)) && !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && php_intval(&value) != 0 {
            return vec![php_intval(&value)];
        }
        vec![]
    }

    /// getOptionsForSchema($onlySelected): `[value, label, selected]` (a MultiSelectField has no empty default)
    fn get_options_for_schema(&self, only_selected: bool) -> Vec<PhpValue> {
        let Some(source) = &self.source_list else { return vec![] };
        let values = self.get_value_array_ids();
        let selected: Vec<(i64, PhpValue)> = if values.is_empty() { vec![] } else { source.by_ids(&values, &self.label_field) };
        let selected_ids: Vec<i64> = selected.iter().map(|(id, _)| *id).collect();
        let items = if only_selected { selected } else { source.items(&self.label_field) };
        items
            .into_iter()
            .map(|(id, label)| {
                PhpValue::assoc(vec![("value", PhpValue::Int(id)), ("label", label), ("selected", PhpValue::Bool(selected_ids.contains(&id)))])
            })
            .collect()
    }

    /// SearchableDropdownTrait::search(): the lazy loaded options for `?term=` as JSON (`token_ok`:
    /// SecurityToken::checkRequest())
    pub fn search(&self, term: Option<&str>, token_ok: bool) -> Response {
        let headers = vec![("content-type", "application/json".to_string())];
        if !token_ok {
            let body = PhpValue::assoc(vec![("message", PhpValue::str("Invalid CSRF token"))]).json_encode();
            return Response { status: 400, headers, body };
        }
        let options: Vec<PhpValue> = match &self.source_list {
            Some(source) => source
                .search(term.unwrap_or(""), &self.label_field, self.lazy_load_limit)
                .into_iter()
                .map(|(id, label)| PhpValue::assoc(vec![("value", PhpValue::Int(id)), ("label", label)]))
                .collect(),
            None => vec![],
        };
        Response { status: 200, headers, body: PhpValue::list(options).json_encode() }
    }

    /// updateDataForSchema()
    fn update_data_for_schema(&self, mut data: PhpValue) -> PhpValue {
        let selected = self.get_options_for_schema(true);
        let value = if selected.is_empty() { PhpValue::Null } else { PhpValue::list(selected) };
        data.set("lazyLoad", PhpValue::Bool(self.is_lazy_loaded));
        data.set("clearable", PhpValue::Bool(self.is_clearable));
        data.set("multi", PhpValue::Bool(self.is_multiple));
        data.set("placeholder", PhpValue::Str(self.get_placeholder()));
        data.set("searchable", PhpValue::Bool(self.is_searchable));
        data.set("value", value);
        data
    }
}

/// `(int)$value`
fn php_intval(v: &PhpValue) -> i64 {
    match v {
        PhpValue::Int(i) => *i,
        PhpValue::Bool(b) => *b as i64,
        _ => {
            let s = v.to_php_string();
            let s = s.trim_start();
            let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))).map_or(s.len(), |(i, _)| i);
            s[..end].parse().unwrap_or(0)
        }
    }
}

impl MultiSelect for SearchableMultiDropdownField {
    fn multi_select(&self) -> &MultiSelectField {
        &self.multi_select_field
    }
    fn multi_select_mut(&mut self) -> &mut MultiSelectField {
        &mut self.multi_select_field
    }
    fn get_value_array(&self) -> Vec<PhpValue> {
        self.get_value_array_ids().into_iter().map(PhpValue::Int).collect()
    }
}

impl FormFieldTrait for SearchableMultiDropdownField {
    /// SearchableDropdownTrait::saveInto() of a many_many field: `$record->$name()->setByIDList()` of the
    /// value's IDs (the has_one `…ID` form is not ported)
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        match &self.save_relation {
            Some(save) if !self.get_name().ends_with("ID") => save(ds, record, &self.get_value_array_ids()),
            None if !self.get_name().ends_with("ID") => match super::multi_select_field::save_relation_ids(ds, record, &self.get_name(), &self.get_value_array_ids()) {
                Some(r) => r,
                None => Err(crate::orm::data_object::OrmError::logic(format!("{}::saveInto() is not ported", self.class_ancestry().first().copied().unwrap_or("")))),
            },
            _ => Err(crate::orm::data_object::OrmError::logic(format!("{}::saveInto() is not ported", self.class_ancestry().first().copied().unwrap_or("")))),
        }
    }
    crate::form_field_boilerplate!(multi_select_field.select_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// SearchableDropdownTrait::performReadonlyTransformation(): a SearchableLookupField of the source list
    fn perform_readonly_transformation(&self) -> FieldRc {
        let mut field = SearchableLookupField::new(&self.get_name(), None);
        field.set_source(self.source_list.clone());
        let field = form_field::casted_copy(self, form_field::rc(field));
        field.borrow_mut().set_readonly(true);
        field
    }
    /// SearchableDropdownTrait::getAttributes(): the name ends with `[]` for a multiple field
    fn get_attributes(&self) -> PhpValue {
        let mut name = self.get_name();
        if self.is_multiple {
            name.push_str("[]");
        }
        select_field::get_attributes(self).merge(&PhpValue::assoc(vec![("name", PhpValue::Str(name))]))
    }
    /// SearchableDropdownTrait::Field(): renderWith($this->getTemplates())
    fn field(&self, r: &Renderer, props: Props) -> String {
        let t = form_field::templates(self, self.base().template.as_deref(), "");
        form_field::render_with(self, r, &t, props)
    }
    /// SearchableMultiDropdownField::getValueForValidation()
    fn get_value_for_validation(&self) -> PhpValue {
        PhpValue::list(self.get_value_array())
    }
    /// SearchableDropdownTrait::dataValue()
    fn data_value(&self) -> PhpValue {
        let ids = self.get_value_array_ids();
        if self.get_name().ends_with("ID") {
            return PhpValue::Int(ids.first().copied().unwrap_or(0));
        }
        PhpValue::list(ids.into_iter().map(PhpValue::Int).collect())
    }
    fn set_submitted_value(&mut self, value: PhpValue) {
        multi_select_field::set_submitted_value(self, value)
    }
    /// MultiOptionFieldValidator with getValidValues(): SearchableDropdownTrait::getSourceValues() is the IDs of
    /// the source list, without the disabled items
    /// getValidValues(): the source IDs that are not disabled
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        if method != "getvalidvalues" {
            return None;
        }
        let sf = &self.multi_select_field.select_field;
        let disabled: Vec<String> = sf.disabled_items.iter().map(|d| d.to_php_string()).collect();
        let valid: Vec<PhpValue> = self
            .source_list
            .as_ref()
            .map(|s| s.items(&self.label_field).into_iter().map(|(id, _)| PhpValue::Int(id)).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .filter(|v: &PhpValue| !disabled.contains(&v.to_php_string()))
            .collect();
        Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Value(PhpValue::list(valid)))
    }
    /// SearchableDropdownTrait::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let data = form_field::get_schema_data_defaults(self);
        let mut data = self.update_data_for_schema(data);
        let mut name = self.get_name();
        if self.is_multiple && !name.contains('[') {
            name.push_str("[]");
        }
        data.set("name", PhpValue::Str(name));
        data.set("disabled", PhpValue::Bool(self.is_disabled() || self.is_readonly()));
        if self.is_lazy_loaded {
            data.set("optionUrl", PhpValue::Str(crate::control::join_links(&[&form_field::link(self, None), "search"])));
        } else {
            data.set("options", PhpValue::list(self.get_options_for_schema(false)));
        }
        data
    }
    /// SearchableDropdownTrait::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let state = PhpValue::assoc(vec![
            ("name", PhpValue::Str(self.get_name())),
            ("id", PhpValue::Str(self.id())),
            ("value", self.get_formatted_value()),
            ("message", self.base().message.get_schema_message()),
            ("data", PhpValue::arr()),
        ]);
        self.update_data_for_schema(state)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "placeholder" | "getplaceholder" => Some(Value::text(self.get_placeholder())),
            "islazyloaded" | "getislazyloaded" => Some(Value::Bool(self.is_lazy_loaded)),
            "isclearable" | "getisclearable" => Some(Value::Bool(self.is_clearable)),
            "issearchable" | "getissearchable" => Some(Value::Bool(self.is_searchable)),
            "labelfield" | "getlabelfield" => Some(Value::text(self.label_field.as_str())),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}
