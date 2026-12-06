//! GridFieldAddExistingAutocompleter (framework/src/Forms/GridField/GridFieldAddExistingAutocompleter.php) –
//! the relation search field with its "Find" and "Link Existing" buttons.
//!
//! doSearch() (the `search` URL handler) and the `addto` action work on the GridField's ORM list.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::control::join_links;
use crate::json::Json;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::{raw2xml, Value};

use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::many_many_list::ManyManyList;

use super::grid_field::{render_with, GridActionContext, GridField, GridFieldComponent, GridList};
use super::grid_field_form_action::GridFieldFormAction;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldAddExistingAutocompleter`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldAddExistingAutocompleter";

/// `GridFieldAddExistingAutocompleter`: search and link existing records to a relation list.
pub struct GridFieldAddExistingAutocompleter {
    /// `$targetFragment`: the GridField fragment the component renders into (e.g. `before`, `buttons-before-left`).
    pub target_fragment: String,
    /// setSearchFields(); empty: scaffoldSearchFields() (the model's searchable fields)
    pub search_fields: Vec<String>,
    /// setPlaceholderText()
    pub placeholder_text: Option<String>,
    /// setResultsFormat(): the template of a search result's label
    pub results_format: String,
}

impl GridFieldAddExistingAutocompleter {
    /// `GridFieldAddExistingAutocompleter::__construct($targetFragment)`; results format `$Title`.
    pub fn new(target_fragment: &str) -> GridFieldAddExistingAutocompleter {
        GridFieldAddExistingAutocompleter { target_fragment: target_fragment.to_string(), search_fields: vec![], placeholder_text: None, results_format: "$Title".into() }
    }

    /// getPlaceholderText(): the labels are `fieldLabel()` of the search fields (the summary field titles)
    pub fn get_placeholder_text(&self, gf: &GridField, r: &Renderer) -> String {
        if let Some(t) = &self.placeholder_text {
            return t.clone();
        }
        let search_fields = if self.search_fields.is_empty() { gf.model.searchable_fields.clone() } else { self.search_fields.clone() };
        let labels: Vec<String> = search_fields
            .iter()
            .map(|f| {
                let name = f.split(':').next().unwrap_or("");
                gf.model.summary_fields.iter().find(|(k, _)| k == name).map(|(_, t)| t.clone()).unwrap_or_else(|| name.to_string())
            })
            .filter(|l| !l.is_empty())
            .collect();
        if !labels.is_empty() {
            r.engine.t(
                "SilverStripe\\Forms\\GridField\\GridField.PlaceHolderWithLabels",
                "Find {type} by {name}",
                &[("type", gf.model.plural_name.clone()), ("name", labels.join(", "))],
            )
        } else {
            r.engine.t("SilverStripe\\Forms\\GridField\\GridField.PlaceHolder", "Find {type}", &[("type", gf.model.plural_name.clone())])
        }
    }
}

impl GridFieldAddExistingAutocompleter {
    /// doSearch(): the records of the model class (not in the list) whose search fields start with the term,
    /// sorted by the first search field, at most `resultsLimit` (20), as JSON `[{label, value, id}]` of the
    /// results format rendered for the record (`render(id, format)`) of the viewable ones (`can_view`)
    pub fn do_search(
        &self,
        gf: &GridField,
        ds: &crate::orm::DataStore,
        search: &str,
        render: &dyn Fn(i64, &str) -> String,
        can_view: &dyn Fn(i64) -> bool,
    ) -> Result<String, OrmError> {
        use crate::orm::data_object_schema::DataObjectSchema;
        let class = &gf.model.class;
        let search_fields = if self.search_fields.is_empty() { gf.model.searchable_fields.clone() } else { self.search_fields.clone() };
        let table = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(class));
        // "$searchField:StartsWith" with the database's default (case insensitive) comparison
        let like = format!("{}%", search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut params = vec![];
        let mut any = vec![];
        for f in &search_fields {
            let name = f.split(':').next().unwrap_or("");
            any.push(format!("\"{table}\".\"{name}\" LIKE ?"));
            params.push(PhpValue::Str(like.clone()));
        }
        // excludeByList($gridField->getList())
        let ids: Vec<String> = gf.list.ids().iter().map(|id| id.to_string()).collect();
        let exclude = if ids.is_empty() { String::new() } else { format!(" AND \"{table}\".\"ID\" NOT IN ({})", ids.join(", ")) };
        let first = search_fields.first().and_then(|f| f.split(':').next()).unwrap_or("ID");
        let sql = format!(
            "SELECT \"{table}\".\"ID\" FROM \"{table}\" WHERE ({}){exclude} ORDER BY \"{table}\".\"{first}\" ASC LIMIT {}",
            any.join(" OR "),
            RESULTS_LIMIT
        );
        let mut json = vec![];
        for row in ds.prepared(&sql, &params)? {
            let id = row.first().map(|(_, v)| v.to_int()).unwrap_or(0);
            if !can_view(id) {
                continue;
            }
            // Convert::html2raw() of the rendered results format (escaped plain text): the whitespace compressed
            let label = render(id, &self.results_format).split_whitespace().collect::<Vec<_>>().join(" ");
            json.push(Json::Map(vec![("label".into(), Json::str(&label)), ("value".into(), Json::str(&label)), ("id".into(), Json::Int(id))]));
        }
        Ok(Json::List(json).encode())
    }
}

/// GridFieldAddExistingAutocompleter::$resultsLimit
const RESULTS_LIMIT: usize = 20;

impl GridFieldComponent for GridFieldAddExistingAutocompleter {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let e = r.engine;
        // TextField('gridfield_relationsearch') with the form's ID prefix
        let search_field = format!(
            "<input type=\"text\" name=\"gridfield_relationsearch\" class=\"text relation-search no-change-track action_gridfield_relationsearch\" id=\"{}_gridfield_relationsearch\" data-search-url=\"{}\" placeholder=\"{}\" />",
            gf.form_id,
            raw2xml(&join_links(&[&gf.link("search")])),
            raw2xml(&self.get_placeholder_text(gf, r)),
        );

        let mut find_action = GridFieldFormAction::new("gridfield_relationfind", &e.translate("SilverStripe\\Forms\\GridField\\GridField.Find", "Find"), "find", PhpValue::str("find"))
            .set_attribute("data-icon", "relationfind")
            .add_extra_class("action_gridfield_relationfind");
        find_action.form_id = Some(gf.form_id.clone());

        let mut add_action =
            GridFieldFormAction::new("gridfield_relationadd", &e.translate("SilverStripe\\Forms\\GridField\\GridField.LinkExisting", "Link Existing"), "addto", PhpValue::str("addto"))
                .add_extra_class("btn btn-outline-secondary action_gridfield_relationadd");
        add_action.icon = Some("link".into());
        add_action.form_id = Some(gf.form_id.clone());
        // `$gridField->State->GridFieldAddRelation(null)`: sets the value when it is not set
        let relation = gf.with_state(|s| {
            let v = s.get("GridFieldAddRelation").cloned();
            if v.is_none() || v == Some(Json::Null) {
                s.set("GridFieldAddRelation", Json::Null);
            }
            v
        });
        if !matches!(relation, Some(Json::Int(_))) {
            add_action = add_action.disabled();
        }

        let fields: Vec<Value> = [search_field, find_action.field(gf, r), add_action.field(gf, r)]
            .into_iter()
            .map(|html| ArrayData::new([("Field", Value::html(html))]).value())
            .collect();
        let data = ArrayData::new([("Fields", Value::List(Rc::new(fields)))]);
        Some(vec![(self.target_fragment.clone(), render_with(r, &[CLASS], data.value(), HashMap::new()))])
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["addto".into(), "find".into()]
    }

    /// handleAction() "addto": the posted relationID in the state; getManipulatedData() of the next render adds
    /// the record (canView()) to the list and clears the state – done here, before the list is read again
    fn handle_action(&self, gf: &GridField, action: &str, _args: &PhpValue, data: &[(String, String)], ctx: &GridActionContext) -> Result<(), OrmError> {
        if action != "addto" {
            return Ok(());
        }
        let Some((_, id)) = data.iter().rev().find(|(k, _)| k == "relationID") else { return Ok(()) };
        if !PhpValue::str(id).truthy() {
            return Ok(());
        }
        let object_id = PhpValue::str(id).to_int();
        gf.with_state(|s| s.set("GridFieldAddRelation", Json::Null));
        if DataObject::get_by_id(ctx.ds, &gf.model.class, object_id)?.is_none() {
            return Ok(());
        }
        match &gf.list_source {
            Some(GridList::ManyMany { parent_class, parent_id, relation }) => {
                if let Some(parent) = DataObject::get_by_id(ctx.ds, parent_class, *parent_id)? {
                    if let Some(list) = ManyManyList::for_relation(&parent, relation) {
                        list.add(ctx.ds, object_id)?;
                    }
                }
            }
            // HasManyList::add(): the foreign key is set to the parent
            Some(GridList::HasMany { parent_class, parent_id, relation }) => {
                if let Some((_, key)) = crate::orm::data_object_schema::DataObjectSchema::has_many_component(parent_class, relation) {
                    if let Some(mut obj) = DataObject::get_by_id(ctx.ds, &gf.model.class, object_id)? {
                        obj.set_field(&key, PhpValue::Int(*parent_id));
                        obj.write(ctx.ds)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
