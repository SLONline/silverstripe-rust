//! SearchContextForm (framework/src/ORM/Search/SearchContextForm.php) – the CMS search/filter
//! form. The CMS renders only its toggle button and the placeholder whose `data-schema` lets the
//! React search component load the form through FormSchema.

use std::collections::HashMap;
use std::rc::Rc;

use crate::json::Json;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// The PHP class name `SilverStripe\ORM\Search\SearchContextForm`.
pub const SEARCH_CONTEXT_FORM: &str = "SilverStripe\\ORM\\Search\\SearchContextForm";

/// `SearchContextForm`: what the CMS needs to render the search form placeholder.
pub struct SearchContextForm {
    /// Form::getHTMLID(): `<controller short name>_SearchForm`
    pub html_id: String,
    /// SearchContextForm::getSchemaData()
    pub schema_data: Json,
}

/// `$SchemaData` (cast as Text): `.JSON` encodes the array
struct SchemaData(String);

impl ViewData for SchemaData {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        match name {
            "json" => Some(Value::text(self.0.as_str())),
            _ => None,
        }
    }
}

impl SearchContextForm {
    /// getSchemaData(): `formSchemaUrl`, `name`, `filters` (search params prefixed `Search__`, or `{}`),
    /// the GridField actions (`gridfield`, `searchAction`, `clearAction`) and `placeholder`
    pub fn new(html_id: String, form_schema_url: String, search_field: &str, filters: Vec<(String, Json)>, extra: Vec<(String, Json)>, placeholder: String) -> SearchContextForm {
        let filters = if filters.is_empty() {
            Json::EmptyObject
        } else {
            Json::Map(filters.into_iter().map(|(k, v)| (format!("Search__{k}"), v)).collect())
        };
        let mut m = vec![
            ("formSchemaUrl".to_string(), Json::str(form_schema_url)),
            ("name".to_string(), Json::str(search_field)),
            ("filters".to_string(), filters),
        ];
        m.extend(extra);
        m.push(("placeholder".to_string(), Json::str(placeholder)));
        SearchContextForm { html_id, schema_data: Json::Map(m) }
    }

    fn render(self: &Rc<Self>, suffix: &str, is_filtered: bool, r: &Renderer) -> String {
        let name = format!("{SEARCH_CONTEXT_FORM}{suffix}");
        let Some(t) = r.engine.find_template(&[name.as_str()], None) else { return String::new() };
        let mut overlay = HashMap::new();
        overlay.insert("isfiltered".to_string(), Value::Bool(is_filtered));
        r.render_template(&t, Value::Obj(self.clone()), overlay)
    }

    /// getPlaceHolder()
    pub fn placeholder(self: &Rc<Self>, is_filtered: bool, r: &Renderer) -> String {
        self.render("_Placeholder", is_filtered, r)
    }

    /// getFilterButton()
    pub fn filter_button(self: &Rc<Self>, is_filtered: bool, r: &Renderer) -> String {
        self.render("_Button", is_filtered, r)
    }
}

/// The form as template scope (`$SearchForm.FilterButton(..)`, `.Placeholder(..)`)
pub struct SearchContextFormRef(pub Rc<SearchContextForm>);

impl ViewData for SearchContextFormRef {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let f = &self.0;
        let filtered = args.first().is_some_and(|a| a.truthy());
        Some(match name {
            "htmlid" | "gethtmlid" => Value::text(f.html_id.as_str()),
            "schemadata" | "getschemadata" => Value::Obj(Rc::new(SchemaData(f.schema_data.encode()))),
            "placeholder" | "getplaceholder" => Value::html(f.placeholder(filtered, r)),
            "filterbutton" | "getfilterbutton" => Value::html(f.filter_button(filtered, r)),
            _ => return None,
        })
    }
}

impl ViewData for SearchContextForm {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "htmlid" | "gethtmlid" => Value::text(self.html_id.as_str()),
            "schemadata" | "getschemadata" => Value::Obj(Rc::new(SchemaData(self.schema_data.encode()))),
            _ => return None,
        })
    }
}

/// prepareSearchFieldsForCMS(): `stacked` and the `Search__` prefix on every field, composite children included
fn prepare_search_fields_for_cms(fields: &crate::forms::field_list::FieldList) {
    for field in fields.items() {
        let children = {
            let mut f = field.borrow_mut();
            f.base_mut().add_extra_class("stacked");
            let name = format!("Search__{}", f.get_name());
            f.set_name(&name);
            f.as_composite().map(|c| c.children.clone())
        };
        if let Some(children) = children {
            prepare_search_fields_for_cms(&children);
        }
    }
}

/// SearchContextForm::__construct($controller, $searchContext, 'SearchForm') of a GridField (the controller),
/// with GridFieldFilterHeader::getSearchForm()'s HTML ID and `form--no-dividers`: a GET form without a security
/// token whose action is the controller's link, loaded with the search params
pub fn build_form(search_fields: crate::forms::field_list::FieldList, controller_link: &str, html_id: &str, search_params: &crate::php_serialize::PhpValue) -> Rc<crate::forms::form::Form> {
    use crate::forms::form::Form;
    prepare_search_fields_for_cms(&search_fields);
    let form = Form::new(&[SEARCH_CONTEXT_FORM], "SearchForm", Some(search_fields), None, None, None);
    form.disable_security_token();
    form.set_form_method("GET", None);
    form.set_form_action(controller_link);
    form.add_extra_class("cms-search-form");
    form.load_data_from(search_params, 0, &[]);
    form.set_html_id(html_id);
    form.add_extra_class("form--no-dividers");
    form
}

/// removeSearchPrefixFromFields(): the field names without `Search__`, composite children included
fn remove_search_prefix_from_fields(fields: &crate::forms::field_list::FieldList) {
    for field in fields.items() {
        let children = {
            let mut f = field.borrow_mut();
            let name = f.get_name().replace("Search__", "");
            f.set_name(&name);
            f.as_composite().map(|c| c.children.clone())
        };
        if let Some(children) = children {
            remove_search_prefix_from_fields(&children);
        }
    }
}

/// prepareValuesForSearchContext($values): the values as the form fields give them (dataValue(), which
/// may transform the value for DB comparisons), else the raw value. `clone $this` is shallow: the form's
/// own fields lose their `Search__` prefix and are loaded with the values, as in PHP.
pub fn prepare_values_for_search_context(form: &crate::forms::form::Form, values: Vec<(String, crate::php_serialize::PhpValue)>) -> Vec<(String, crate::php_serialize::PhpValue)> {
    use crate::php_serialize::{Key, PhpValue};
    let fields = form.fields();
    remove_search_prefix_from_fields(&fields);
    form.load_data_from(&PhpValue::Array(values.iter().map(|(k, v)| (Key::from_str(k), v.clone())).collect()), 0, &[]);
    // Get the values from the form where possible, as form fields may transform the value for DB comparisons
    values
        .into_iter()
        .map(|(name, raw)| {
            let value = fields.data_field_by_name(&name).map(|f| f.borrow().data_value()).filter(|v| !matches!(v, PhpValue::Null));
            (name, value.unwrap_or(raw))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::field_list::FieldList;
    use crate::forms::form_field::rc;
    use crate::forms::text_field::TextField;
    use crate::php_serialize::PhpValue;

    #[test]
    fn prepare_values() {
        let fields = FieldList::new(vec![rc(TextField::new("Title", None, PhpValue::str(""), None)), rc(TextField::new("Name", None, PhpValue::str(""), None))]);
        let form = build_form(fields, "admin/x", "Form_SearchForm", &PhpValue::Array(vec![]));
        assert!(form.fields().data_field_by_name("Search__Title").is_some());
        let values = prepare_values_for_search_context(&form, vec![("Title".into(), PhpValue::str("abc")), ("Other".into(), PhpValue::Int(3))]);
        assert_eq!(values, vec![("Title".into(), PhpValue::str("abc")), ("Other".into(), PhpValue::Int(3))]);
        // the form's own fields lose the prefix (`clone $this` is shallow)
        assert!(form.fields().data_field_by_name("Title").is_some());
        assert!(form.fields().data_field_by_name("Search__Title").is_none());
    }
}
