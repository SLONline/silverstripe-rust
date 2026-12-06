//! GridField (framework/src/Forms/GridField/GridField.php) – a list of records rendered as a
//! table by its components (GridFieldConfig). The records come from the caller as
//! [`GridRecord`]s, the model's metadata (summary/searchable fields, sortable columns) as a
//! [`GridModel`].

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::control::join_links;
use crate::json::Json;
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::{raw2xml, Value, ViewData};

use super::grid_state::{GridState, GridStateData};

/// PHP class name (`SilverStripe\Forms\GridField\GridField`).
pub const GRID_FIELD: &str = "SilverStripe\\Forms\\GridField\\GridField";

/// GridField::FRAGMENT_REGEX
fn fragment_regex() -> regex::Regex {
    regex::Regex::new(r"(?i)\$DefineFragment\(([a-z0-9\-_]+)\)").unwrap()
}

/// A record of the GridField's list
pub trait GridRecord {
    /// The record's `ID`.
    fn id(&self) -> i64;
    /// The record's `ClassName`.
    fn class_name(&self) -> String;
    /// GridField::getDataFieldValue() – `$record->relField($fieldName)`
    fn field(&self, name: &str) -> Value;
    /// `$record->canView()`; true by default.
    fn can_view(&self) -> bool {
        true
    }
    /// `$record->canEdit()`; true by default.
    fn can_edit(&self) -> bool {
        true
    }
    /// `$record->canDelete()`; true by default.
    fn can_delete(&self) -> bool {
        true
    }
    /// DataObject::getStatusFlagMarkup()
    fn status_flag_markup(&self, _css_class: &str) -> String {
        String::new()
    }
    /// The record as `Any`, for downcasting to its concrete type.
    fn as_any(&self) -> &dyn Any;
}

/// What a URL handler needs from outside the GridField
#[derive(Default)]
pub struct UrlContext {
    /// `$form->getController()->Title()`
    pub controller_title: String,
    /// `Security::getCurrentUser()->Name`
    pub member_name: String,
    /// the URL segments after the handler's action (`SearchForm/schema` → `["schema"]`)
    pub rest: Vec<String>,
    /// `$request->getURL()` (the FormSchema ID of a schema request)
    pub url: String,
    /// the `X-Formschema-Request` header
    pub schema_header: Option<String>,
}

/// What the GridField needs to know about its model class (the `singleton()` calls)
#[derive(Clone, Default)]
pub struct GridModel {
    /// The model class name (`$gridField->getModelClass()`).
    pub class: String,
    /// i18n_plural_name()
    pub plural_name: String,
    /// summaryFields(): column → title
    pub summary_fields: Vec<(String, String)>,
    /// searchableFields() keys
    pub searchable_fields: Vec<String>,
    /// SS_List::canSortBy()
    pub sortable: Vec<String>,
    /// SS_List::canFilterBy()
    pub filterable: Vec<String>,
    /// DataObject.general_search_field_name / the search form's first field
    pub general_search_field: String,
    /// DataObject::getRequireSudoMode()
    pub require_sudo_mode: bool,
    /// SearchContext::getSearchFields(): the searchable fields as form fields (GridFieldFilterHeader's SearchForm)
    pub search_fields: Vec<crate::search::search_context::SearchFieldSpec>,
}

/// A GridField component (GridField_HTMLProvider, GridField_ColumnProvider,
/// GridField_DataManipulator, GridField_ActionProvider, GridField_StateProvider, GridField_SaveHandler)
pub trait GridFieldComponent: Any {
    /// The component's PHP class name.
    fn class(&self) -> &'static str;
    /// GridField_SaveHandler::handleSave(): called when the form of the grid field is saved into `record`
    fn handle_save(
        &self,
        _grid: &crate::forms::grid_field_form_field::GridFieldFormField,
        _ds: &crate::orm::DataStore,
        _record: &mut crate::orm::data_object::DataObject,
    ) -> Result<(), crate::orm::data_object::OrmError> {
        Ok(())
    }
    /// GridField_HTMLProvider::getHTMLFragments()
    fn html_fragments(&self, _gf: &GridField, _r: &Renderer) -> Option<Vec<(String, String)>> {
        None
    }
    /// Whether the component is a `GridField_ColumnProvider`; false by default.
    fn is_column_provider(&self) -> bool {
        false
    }
    /// `GridField_ColumnProvider::augmentColumns()`: add the component's columns to `columns`.
    fn augment_columns(&self, _gf: &GridField, _columns: &mut Vec<String>) {}
    /// `GridField_ColumnProvider::getColumnsHandled()`: the columns this component renders.
    fn columns_handled(&self, _gf: &GridField) -> Vec<String> {
        vec![]
    }
    /// getColumnContent(): None is PHP null
    fn column_content(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str, _r: &Renderer) -> Option<String> {
        None
    }
    /// `GridField_ColumnProvider::getColumnAttributes()`: HTML attributes of a cell.
    fn column_attributes(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Vec<(String, String)> {
        vec![]
    }
    /// getColumnMetadata()['title']
    fn column_title(&self, _gf: &GridField, _column: &str) -> Option<String> {
        None
    }
    /// Whether the component is a `GridField_DataManipulator`; false by default.
    fn is_data_manipulator(&self) -> bool {
        false
    }
    /// GridField_DataManipulator::getManipulatedData()
    fn manipulate(&self, _gf: &GridField, list: GridFieldList, _r: &Renderer) -> GridFieldList {
        list
    }
    /// GridField_ActionProvider::getActions()
    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec![]
    }
    /// GridField_ActionProvider::handleAction(): an Err is the exception it throws (a ValidationException …)
    fn handle_action(&self, _gf: &GridField, _action: &str, _args: &PhpValue, _data: &[(String, String)], _ctx: &GridActionContext) -> Result<(), OrmError> {
        Ok(())
    }
    /// GridField_StateProvider::initDefaultState()
    fn init_default_state(&self, _state: &mut GridStateData) {}
    /// GridField_URLHandler::getURLHandlers(): a GET to `field/<name>/<action>`
    fn handle_url(&self, _gf: &GridField, _action: &str, _ctx: &UrlContext, _r: &Renderer) -> Option<crate::control::Response> {
        None
    }
    /// GridField_ActionMenuItem
    fn action_menu_item(&self) -> Option<&dyn ActionMenuItem> {
        None
    }
    /// The component as `Any`, for downcasting to its concrete type.
    fn as_any(&self) -> &dyn Any;
}

/// GridField_ActionMenuItem (+ GridField_ActionMenuLink)
pub trait ActionMenuItem {
    /// `GridField_ActionMenuItem::getTitle()`: the item's label.
    fn title(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> String;
    /// `GridField_ActionMenuItem::getGroup()`: the menu group; None hides the item.
    fn group(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str) -> Option<String>;
    /// `GridField_ActionMenuItem::getExtraData()`: extra data for the React action menu.
    fn extra_data(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str) -> Json;
    /// getExtraData() of an item that needs the translator
    fn extra_data_with(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, _r: &Renderer) -> Json {
        self.extra_data(gf, record, column)
    }
    /// GridField_ActionMenuLink::getUrl(); None for a submit item
    fn url(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str) -> Option<String>;
}

/// What an alter action needs from outside the GridField
pub struct GridActionContext<'a, 'r> {
    /// The data store the action reads and writes.
    pub ds: &'a DataStore,
    /// The translator for messages of the action.
    pub i18n: &'a crate::view::i18n::Translator,
    /// The renderer (the records of a DataList are made with it).
    pub renderer: &'a Renderer<'r>,
}

/// The ORM list of the GridField (getList()) that the alter actions change
#[derive(Clone, Debug)]
pub enum GridList {
    /// `DataList::create($class)`
    DataList {
        /// the model class of the list
        class: String,
    },
    /// `$parent->$relation()` (a ManyManyList)
    ManyMany {
        /// the class of the record that owns the relation
        parent_class: String,
        /// the ID of that record
        parent_id: i64,
        /// the relation name
        relation: String,
    },
    /// `$parent->$relation()` (a HasManyList)
    HasMany {
        /// the class of the record that owns the relation
        parent_class: String,
        /// the ID of that record
        parent_id: i64,
        /// the relation name
        relation: String,
    },
}

/// Makes the GridField record of a DataObject of a [`GridFieldList::DataList`] (the caller's view of the
/// model: its permissions, status flags and computed columns)
pub type RecordFactory = Rc<dyn Fn(&DataStore, DataObject, &Renderer) -> Rc<dyn GridRecord>>;

/// `GridField::$list`: the SS_List given to GridField::create() / setList(). An ArrayList holds records the
/// caller made; a DataList is a query that runs only when the GridField reads it (count(), the records of
/// a page), through the current DataStore (`DataStore::enter()`), like PHP's global connection. Both are
/// Limitable, Sortable and Filterable.
#[derive(Clone)]
pub enum GridFieldList {
    /// `ArrayList`: the records in memory
    ArrayList(Vec<Rc<dyn GridRecord>>),
    /// `DataList` (or a relation list): the query and the record of each DataObject it returns
    DataList(DataList, RecordFactory),
}

impl From<Vec<Rc<dyn GridRecord>>> for GridFieldList {
    fn from(records: Vec<Rc<dyn GridRecord>>) -> GridFieldList {
        GridFieldList::ArrayList(records)
    }
}

impl GridFieldList {
    /// A DataList whose DataObjects become GridField records through `record`.
    pub fn data_list(list: DataList, record: impl Fn(&DataStore, DataObject, &Renderer) -> Rc<dyn GridRecord> + 'static) -> GridFieldList {
        GridFieldList::DataList(list, Rc::new(record))
    }

    /// The DataList, when the list is one (`$list instanceof DataList`).
    pub fn as_data_list(&self) -> Option<&DataList> {
        match self {
            GridFieldList::DataList(list, _) => Some(list),
            GridFieldList::ArrayList(_) => None,
        }
    }

    /// `count()`: SQL `COUNT` for a DataList (0 without a current DataStore).
    pub fn count(&self) -> i64 {
        match self {
            GridFieldList::ArrayList(items) => items.len() as i64,
            GridFieldList::DataList(list, _) => DataStore::with_current(|ds| list.count(ds).unwrap_or(0)).unwrap_or(0),
        }
    }

    /// `limit($length, $offset)` (SS_Limitable); a None length is no limit.
    pub fn limit(self, length: Option<i64>, offset: i64) -> GridFieldList {
        let offset = offset.max(0);
        match self {
            GridFieldList::ArrayList(items) => {
                let rest = items.into_iter().skip(offset as usize);
                GridFieldList::ArrayList(match length {
                    Some(n) => rest.take(n.max(0) as usize).collect(),
                    None => rest.collect(),
                })
            }
            GridFieldList::DataList(list, record) => GridFieldList::DataList(list.limit_offset(length.map(|n| n.max(0) as usize), offset as usize), record),
        }
    }

    /// `sort($column, $direction)` (SS_Sortable): a DataList sorts in SQL (an invalid column is an
    /// InvalidArgumentException), an ArrayList by the record values (NULL first, numbers numerically,
    /// strings case-insensitively)
    pub fn sort(self, column: &str, direction: &str, r: &Renderer) -> Result<GridFieldList, String> {
        match self {
            GridFieldList::ArrayList(mut items) => {
                items.sort_by(|a, b| {
                    let o = super::grid_field_sortable_header::compare(&a.field(column), &b.field(column), r);
                    if direction.eq_ignore_ascii_case("desc") {
                        o.reverse()
                    } else {
                        o
                    }
                });
                Ok(GridFieldList::ArrayList(items))
            }
            GridFieldList::DataList(list, record) => Ok(GridFieldList::DataList(list.sort_columns(&[(column.to_string(), direction.to_string())])?, record)),
        }
    }

    /// `prepopulateCaches()` of a DataList (the onPrepopulateCaches extensions, e.g. Versioned's version
    /// number cache); nothing for an ArrayList
    pub fn prepopulate_caches(&self) {
        if let GridFieldList::DataList(list, _) = self {
            DataStore::with_current(|ds| list.prepopulate_caches(ds));
        }
    }

    /// The records in list order (`foreach ($list as $record)`): a DataList runs its query.
    pub fn items(&self, r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
        match self {
            GridFieldList::ArrayList(items) => items.clone(),
            GridFieldList::DataList(list, record) => DataStore::with_current(|ds| match list.to_vec(ds) {
                Ok(objects) => objects.into_iter().map(|o| record(ds, o, r)).collect(),
                Err(_) => vec![],
            })
            .unwrap_or_default(),
        }
    }

    /// `byID($id)`: a DataList reads the one record.
    pub fn by_id(&self, id: i64, r: &Renderer) -> Option<Rc<dyn GridRecord>> {
        match self {
            GridFieldList::ArrayList(items) => items.iter().find(|rec| rec.id() == id).cloned(),
            GridFieldList::DataList(list, record) => {
                DataStore::with_current(|ds| list.clone().filter("ID", PhpValue::Int(id)).first(ds).ok().flatten().map(|o| record(ds, o, r))).flatten()
            }
        }
    }

    /// Whether `byID($id)` finds a record (the same query, without making the record).
    pub fn has_id(&self, id: i64) -> bool {
        match self {
            GridFieldList::ArrayList(items) => items.iter().any(|rec| rec.id() == id),
            GridFieldList::DataList(list, _) => {
                DataStore::with_current(|ds| list.clone().filter("ID", PhpValue::Int(id)).first(ds).ok().flatten().is_some()).unwrap_or(false)
            }
        }
    }

    /// `column('ID')`
    pub fn ids(&self) -> Vec<i64> {
        match self {
            GridFieldList::ArrayList(items) => items.iter().map(|rec| rec.id()).collect(),
            GridFieldList::DataList(list, _) => DataStore::with_current(|ds| list.ids(ds).unwrap_or_default()).unwrap_or_default(),
        }
    }
}

/// `GridField`: a list of records rendered as a table by its components.
pub struct GridField {
    /// The field name.
    pub name: String,
    /// Title(): false in the CMS lists
    pub title: Option<String>,
    /// The form's HTML ID (`Form_EditForm`) – FormField::ID() prefix
    pub form_id: String,
    /// Form::FormAction(): FormField::Link() base
    pub form_action: String,
    /// Metadata of the model class (`singleton($modelClass)`).
    pub model: GridModel,
    /// The list (`getList()`).
    pub list: GridFieldList,
    /// the ORM list behind `list` (None: the alter actions that write are not available)
    pub list_source: Option<GridList>,
    /// The components (`GridFieldConfig::getComponents()`).
    pub components: RefCell<Vec<Rc<dyn GridFieldComponent>>>,
    /// The extra CSS classes (`addExtraClass()`); `grid-field` initially.
    pub extra_classes: RefCell<Vec<String>>,
    /// `FormField::setDescription()`.
    pub description: Option<String>,
    /// FormField::setAttribute() values (`TRUE_ATTR` for a bare attribute)
    pub attributes: RefCell<Vec<(String, String)>>,
    readonly: Cell<bool>,
    state: RefCell<Option<GridState>>,
    /// request variables (GET then POST) – the `gridState-<name>-<n>` state
    pub request_vars: Vec<(String, String)>,
    /// whether the request was routed to an action of the controller (`$request->param('Action')`)
    pub request_has_action: bool,
    /// SudoModeService::check()
    pub sudo_mode_active: bool,
    /// Form::getFormRequiresSudoMode()
    pub form_requires_sudo_mode: bool,
    /// the readonly components allowed by performReadonlyTransformation()
    pub readonly_components: Vec<&'static str>,
    /// GridField_FormAction states to store in the session (SessionStore::save())
    pub session_writes: RefCell<Vec<(String, PhpValue)>>,
    /// a ViewButton factory for performReadonlyTransformation()
    pub view_button: fn() -> Rc<dyn GridFieldComponent>,
    /// FormField::Type(): `grid`, or the short class name of a GridField subclass
    pub field_type: String,
    /// GridFieldStateManager::getStateKey(): the number of GridFieldDetailForm_ItemRequest controllers around
    /// the form (0 for a top level list, 1 for a list in an item edit form)
    pub state_level: usize,
    /// GridFieldLazyLoader::isInTabSet(): the field's container fields include a TabSet
    pub in_tab_set: bool,
    /// the request's `X-Pjax` header
    pub pjax_header: Option<String>,
}

impl GridField {
    /// `GridField::__construct()`: adds a `GridState_Component` when `components` has none.
    pub fn new(name: &str, form_id: &str, form_action: &str, model: GridModel, list: impl Into<GridFieldList>, components: Vec<Rc<dyn GridFieldComponent>>) -> GridField {
        let mut components = components;
        // setConfig(): GridState_Component is always there
        if !components.iter().any(|c| c.class() == super::grid_state_component::CLASS) {
            components.push(Rc::new(super::grid_state_component::GridStateComponent));
        }
        GridField {
            name: name.to_string(),
            title: None,
            form_id: form_id.to_string(),
            form_action: form_action.to_string(),
            model,
            list: list.into(),
            list_source: None,
            components: RefCell::new(components),
            field_type: "grid".to_string(),
            state_level: 0,
            in_tab_set: false,
            pjax_header: None,
            extra_classes: RefCell::new(vec!["grid-field".to_string()]),
            description: None,
            attributes: RefCell::new(vec![]),
            readonly: Cell::new(false),
            state: RefCell::new(None),
            request_vars: vec![],
            request_has_action: false,
            sudo_mode_active: false,
            form_requires_sudo_mode: false,
            readonly_components: DEFAULT_READONLY_COMPONENTS.to_vec(),
            session_writes: RefCell::new(vec![]),
            view_button: || Rc::new(super::grid_field_view_button::GridFieldViewButton::default()),
        }
    }

    /// `FormField::addExtraClass()`: add space-separated classes, skipping duplicates.
    pub fn add_extra_class(&self, class: &str) {
        let mut ec = self.extra_classes.borrow_mut();
        for c in class.split_whitespace() {
            if !ec.iter().any(|e| e == c) {
                ec.push(c.to_string());
            }
        }
    }

    /// `GridField::isReadonly()`.
    pub fn is_readonly(&self) -> bool {
        self.readonly.get()
    }

    /// GridField::setReadonly()
    pub fn set_readonly(&self, readonly: bool) {
        self.readonly.set(readonly);
        self.with_state(|s| s.set("Readonly", Json::Bool(readonly)));
    }

    /// `GridFieldConfig::getComponents()`: a copy of the component list.
    pub fn components(&self) -> Vec<Rc<dyn GridFieldComponent>> {
        self.components.borrow().clone()
    }

    /// `GridFieldConfig::getComponentByType()`: the first component of type `T`.
    pub fn component<T: 'static>(&self) -> Option<Rc<dyn GridFieldComponent>> {
        self.components().into_iter().find(|c| c.as_any().is::<T>())
    }

    /// `GridFieldConfig::removeComponentsByType()`: remove the components with this PHP class name.
    pub fn remove_components(&self, class: &str) {
        self.components.borrow_mut().retain(|c| c.class() != class);
    }

    /// FormField::ID()
    pub fn id(&self) -> String {
        format!("{}_{}", self.form_id, crate::forms::raw2htmlid(&self.name))
    }

    /// FormField::Link(): `<form action>/field/<name>/<action>`
    pub fn link(&self, action: &str) -> String {
        join_links(&[&self.form_action, &format!("field/{}", self.name), action])
    }

    fn request_var(&self, name: &str) -> Option<&str> {
        self.request_vars.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// GridFieldStateManager::getStateKey()
    pub fn state_key(&self) -> String {
        format!("gridState-{}-{}", self.name, self.state_level)
    }

    /// GridField::initState()
    fn init_state(&self) -> GridState {
        let mut state = GridState::default();
        if let Some(s) = self.request_var(&self.state_key()).filter(|s| !s.is_empty()) {
            state.set_value(s);
        }
        for c in self.components() {
            c.init_default_state(&mut state.data);
        }
        state
    }

    /// GridField::getState(): the GridState_Data
    pub fn with_state<T>(&self, f: impl FnOnce(&mut GridStateData) -> T) -> T {
        let mut st = self.state.borrow_mut();
        if st.is_none() {
            *st = Some(self.init_state());
        }
        f(&mut st.as_mut().unwrap().data)
    }

    /// GridField::getState(false)->setValue()
    pub fn set_state_value(&self, value: &str) {
        self.with_state(|_| ());
        self.state.borrow_mut().as_mut().unwrap().set_value(value);
    }

    /// GridState::getValue()
    pub fn state_value(&self) -> String {
        self.with_state(|_| ());
        self.state.borrow().as_ref().unwrap().value()
    }

    /// GridField::addAllStateToUrl()
    pub fn add_all_state_to_url(&self, link: &str) -> String {
        self.add_all_state_to_url_with(link, &self.state_value())
    }

    /// addAllStateToUrl() of a clone whose state value is `value` (GridState::getValue())
    pub fn add_all_state_to_url_with(&self, link: &str, value: &str) -> String {
        let mut link = link.to_string();
        if self.request_has_action {
            let own = self.state_key();
            let mut params: Vec<(String, String)> = vec![];
            for (k, v) in &self.request_vars {
                if k.to_ascii_lowercase().starts_with("gridstate") && *k != own {
                    match params.iter_mut().find(|(pk, _)| pk == k) {
                        Some(e) => e.1 = v.clone(),
                        None => params.push((k.clone(), v.clone())),
                    }
                }
            }
            for (k, v) in params {
                link = set_get_var(&k, &v, &link);
            }
        }
        // GridFieldStateManager::addStateToURL()
        if value == "{}" {
            return link;
        }
        set_get_var(&self.state_key(), value, &link)
    }

    /// GridField::getColumns()
    pub fn columns(&self) -> Vec<String> {
        let mut columns = vec![];
        for c in self.components() {
            if c.is_column_provider() {
                c.augment_columns(self, &mut columns);
            }
        }
        columns
    }

    /// The number of columns (`count($this->getColumns())`).
    pub fn column_count(&self) -> usize {
        self.columns().len()
    }

    fn column_handlers(&self, column: &str) -> Vec<Rc<dyn GridFieldComponent>> {
        self.components().into_iter().filter(|c| c.is_column_provider() && c.columns_handled(self).iter().any(|h| h == column)).collect()
    }

    /// GridField::getColumnContent()
    pub fn column_content(&self, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> String {
        let mut out = String::new();
        for h in self.column_handlers(column) {
            if let Some(c) = h.column_content(self, record, column, r) {
                out.push_str(&c);
            }
        }
        out
    }

    /// GridField::getColumnAttributes()
    pub fn column_attributes(&self, record: &Rc<dyn GridRecord>, column: &str) -> Vec<(String, String)> {
        let mut attrs: Vec<(String, String)> = vec![];
        for h in self.column_handlers(column) {
            for (k, v) in h.column_attributes(self, record, column) {
                match attrs.iter_mut().find(|(ak, _)| *ak == k) {
                    Some(e) => e.1 = v,
                    None => attrs.push((k, v)),
                }
            }
        }
        attrs
    }

    /// GridField::getColumnMetadata()['title']
    pub fn column_title(&self, column: &str) -> Option<String> {
        let mut title = None;
        for h in self.column_handlers(column) {
            title = h.column_title(self, column);
        }
        title
    }

    /// GridField::handleRequest() for a component URL handler (`field/<name>/<action>`)
    pub fn handle_url(&self, action: &str, ctx: &UrlContext, r: &Renderer) -> Option<crate::control::Response> {
        self.components().iter().find_map(|c| c.handle_url(self, action, ctx, r))
    }

    /// getManipulatedList() without the GridFieldPaginator (`->limit(null)`)
    pub fn unpaginated_list(&self, r: &Renderer) -> GridFieldList {
        let mut list = self.list.clone();
        for c in self.components() {
            if c.is_data_manipulator() && c.class() != super::grid_field_paginator::CLASS {
                list = c.manipulate(self, list, r);
            }
        }
        list
    }

    /// GridField::getManipulatedList()
    pub fn manipulated_list(&self, r: &Renderer) -> GridFieldList {
        let mut list = self.list.clone();
        for c in self.components() {
            if c.is_data_manipulator() {
                list = c.manipulate(self, list, r);
            }
        }
        list
    }

    /// GridField::performReadonlyTransformation() applied to this field's config
    pub fn perform_readonly_transformation(&self) {
        let had_edit_button = self.components().iter().any(|c| c.class() == super::grid_field_edit_button::CLASS);
        self.components.borrow_mut().retain(|c| self.readonly_components.contains(&c.class()));
        let has_view = self.components().iter().any(|c| c.class() == super::grid_field_view_button::CLASS);
        if had_edit_button && !has_view && self.readonly_components.contains(&super::grid_field_view_button::CLASS) {
            self.components.borrow_mut().push((self.view_button)());
        }
    }

    /// GridField::handleAlterAction(): Ok(false) when no component handles the action (PHP throws an
    /// InvalidArgumentException)
    pub fn handle_alter_action(&self, action: &str, args: &PhpValue, data: &[(String, String)], ctx: &GridActionContext) -> Result<bool, OrmError> {
        let action = action.to_ascii_lowercase();
        for c in self.components() {
            if c.actions(self).iter().any(|a| a.to_ascii_lowercase() == action) {
                c.handle_action(self, &action, args, data, ctx)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// GridField::gridFieldAlterAction() after the CSRF check: the posted GridState, then the actions of the
    /// posted `action_gridFieldAlterAction?StateID=<key>` buttons with their state from the StateStore
    /// (`load`: SessionStore::load()). Ok(false) for an action no component handles.
    pub fn grid_field_alter_action(&self, data: &[(String, String)], load: &dyn Fn(&str) -> PhpValue, ctx: &GridActionContext) -> Result<bool, OrmError> {
        let state_key = format!("{}[GridState]", self.name);
        if let Some((_, v)) = data.iter().rev().find(|(k, _)| *k == state_key) {
            self.set_state_value(v);
        }
        for (key, _) in data {
            if let Some(id) = key.strip_prefix("action_gridFieldAlterAction?StateID=") {
                let change = load(id);
                let name = change.get("actionName").map(|v| v.to_php_string()).unwrap_or_default();
                let args = change.get("args").cloned().unwrap_or(PhpValue::Array(vec![]));
                if !self.handle_alter_action(&name, &args, data, ctx)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// FormField::extraClass()
    pub fn extra_class(&self) -> String {
        let mut classes = vec![self.field_type.clone()];
        classes.extend(self.extra_classes.borrow().iter().cloned());
        if self.title.as_deref().unwrap_or("").is_empty() {
            classes.push("form-group--no-label".into());
        }
        classes.join(" ")
    }

    /// GridField::FieldHolder()
    pub fn field_holder(self: &Rc<Self>, r: &Renderer) -> String {
        // sudo mode: read-only when the model requires it and it is not active
        self.set_readonly(false);
        if self.model.require_sudo_mode && !self.sudo_mode_active {
            self.perform_readonly_transformation();
            self.set_readonly(true);
            self.add_sudo_mode_component();
            // the view links reload the form in read-only mode: no `view` suffix
            for c in self.components() {
                if let Some(vb) = c.as_any().downcast_ref::<super::grid_field_view_button::GridFieldViewButton>() {
                    vb.suffix_view_to_url.set(false);
                }
            }
        }

        let columns = self.columns();
        let list = self.manipulated_list(r);

        let mut content: Vec<(String, String)> = ["before", "after", "header", "footer"].iter().map(|k| (k.to_string(), String::new())).collect();
        for c in self.components() {
            if let Some(frags) = c.html_fragments(self, r) {
                for (k, v) in frags {
                    let k = k.to_ascii_lowercase();
                    match content.iter_mut().find(|(ck, _)| *ck == k) {
                        Some(e) => {
                            e.1.push_str(&v);
                            e.1.push('\n');
                        }
                        None => content.push((k, format!("{v}\n"))),
                    }
                }
            }
        }
        for e in content.iter_mut() {
            e.1 = e.1.trim().to_string();
        }
        replace_fragments(&mut content);

        let get = |content: &Vec<(String, String)>, k: &str| content.iter().find(|(ck, _)| ck == k).map(|(_, v)| v.clone()).unwrap_or_default();

        // Note we can't rely on GridFieldPaginator to get the total, because it may get that count before
        // other components edit the list.
        let total = list.count() as usize;
        let mut body = String::new();
        if total > 0 {
            let mut rows = vec![];
            // Versioned::prepopulateVersionNumberCache() (onPrepopulateCaches) for the canView() checks below
            list.prepopulate_caches();
            for (index, record) in list.items(r).iter().enumerate() {
                if !record.can_view() {
                    continue;
                }
                let mut row = String::new();
                for column in &columns {
                    let col = self.column_content(record, column, r);
                    let attrs = self.column_attributes(record, column);
                    row.push_str(&create_tag("td", &attrs.iter().map(|(k, v)| (k.as_str(), Some(v.clone()))).collect::<Vec<_>>(), &col));
                }
                let mut classes = vec!["ss-gridfield-item"];
                if index == 0 {
                    classes.push("first");
                }
                if index == total - 1 {
                    classes.push("last");
                }
                classes.push(if index % 2 == 1 { "even" } else { "odd" });
                let attrs = vec![
                    ("class", Some(classes.join(" "))),
                    ("role", Some("row".to_string())),
                    // ModelData records (no ID / ClassName) leave them out
                    ("data-id", Some(record.id()).filter(|id| *id != 0).map(|id| id.to_string())),
                    ("data-class", Some(record.class_name()).filter(|c| !c.is_empty())),
                ];
                rows.push(create_tag("tr", &attrs, &row));
            }
            body = rows.join("\n");
        }
        if body.is_empty() {
            let no_items = r.engine.translate("SilverStripe\\Forms\\GridField\\GridField.NoItemsFound", "No items found");
            let cell = create_tag("td", &[("colspan", Some(columns.len().to_string()))], &no_items);
            body = create_tag("tr", &[("class", Some("ss-gridfield-item ss-gridfield-no-items".into())), ("role", Some("row".into()))], &cell);
        }

        let header = get(&content, "header");
        let footer = get(&content, "footer");
        let header = if header.is_empty() { String::new() } else { create_tag("thead", &[], &header) };
        let body = create_tag("tbody", &[("class", Some("ss-gridfield-items".into()))], &body);
        let footer = if footer.is_empty() { String::new() } else { create_tag("tfoot", &[], &footer) };

        self.add_extra_class("ss-gridfield grid-field field");
        let mut fieldset: Vec<(&str, Option<String>)> = vec![
            ("class", Some(self.extra_class())),
            ("id", Some(self.id())),
            ("readonly", self.is_readonly().then(|| TRUE_ATTR.to_string())),
        ];
        let attributes = self.attributes.borrow().clone();
        for (k, v) in &attributes {
            fieldset.push((k.as_str(), Some(v.clone())));
        }
        fieldset.push(("data-url", Some(self.link(""))));
        fieldset.push(("data-name", Some(self.name.clone())));

        let mut after = get(&content, "after");
        if let Some(d) = self.description.as_deref().filter(|d| !d.is_empty()) {
            after.push_str(&create_tag("span", &[("class", Some("description".into()))], d));
        }
        let table = create_tag(
            "table",
            &[("id", None), ("class", Some("table grid-field__table".into())), ("cellpadding", Some("0".into())), ("cellspacing", Some("0".into()))],
            &format!("{header}\n{footer}\n{body}"),
        );
        create_tag("fieldset", &fieldset, &format!("{}{}{}", get(&content, "before"), table, after))
    }

    /// GridField::addSudoModeComponent(): GridFieldSudoMode after GridFieldToolbarHeader
    fn add_sudo_mode_component(&self) {
        let comp: Rc<dyn GridFieldComponent> = Rc::new(super::grid_field_sudo_mode::GridFieldSudoMode { section_title: self.title.clone().unwrap_or_default(), column_count: self.column_count() });
        let mut comps = self.components.borrow_mut();
        let pos = comps.iter().position(|c| c.class() == super::grid_field_toolbar_header::CLASS).map(|i| i + 1).unwrap_or(0);
        comps.insert(pos, comp);
    }

    /// The GridField as template scope (GridFieldToolbarHeader)
    pub fn value(self: &Rc<Self>) -> Value {
        Value::Obj(Rc::new(GridFieldRef(self.clone())))
    }
}

/// Marker for a value-less attribute (`true` in HTML::createTag())
pub const TRUE_ATTR: &str = "\u{0}true";

/// HTML::createTag()
pub fn create_tag(tag: &str, attrs: &[(&str, Option<String>)], content: &str) -> String {
    let mut s = format!("<{tag}");
    for (k, v) in attrs {
        let Some(v) = v else { continue };
        if v == TRUE_ATTR {
            s.push(' ');
            s.push_str(k);
        } else if !v.is_empty() || *k == "alt" {
            s.push_str(&format!(" {k}=\"{}\"", raw2xml(v)));
        }
    }
    if matches!(tag, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr") {
        s.push('>');
        return s;
    }
    format!("{s}>{content}</{tag}>")
}

/// The fragment placeholder loop of FieldHolder()
fn replace_fragments(content: &mut Vec<(String, String)>) {
    let re = fragment_regex();
    let mut deferred: HashMap<String, usize> = HashMap::new();
    let mut guard = 0;
    while content.iter().any(|(_, v)| re.is_match(v)) && guard < 100 {
        guard += 1;
        let keys: Vec<String> = content.iter().map(|(k, _)| k.clone()).collect();
        for key in keys {
            let Some(value) = content.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone()) else { continue };
            let names: Vec<String> = re.captures_iter(&value).map(|c| c[1].to_ascii_lowercase()).collect();
            if names.is_empty() {
                continue;
            }
            for name in names {
                let fragment = content.iter().find(|(k, _)| *k == name).map(|(_, v)| v.clone()).unwrap_or_default();
                if re.is_match(&fragment) {
                    // defer: move to the end
                    let n = deferred.entry(key.clone()).or_insert(0);
                    *n += 1;
                    if let Some(i) = content.iter().position(|(k, _)| *k == key) {
                        let e = content.remove(i);
                        content.push(e);
                    }
                    break;
                }
                let pat = regex::Regex::new(&format!(r"(?i)\$DefineFragment\({}\)", regex::escape(&name))).unwrap();
                if let Some(e) = content.iter_mut().find(|(k, _)| *k == key) {
                    e.1 = pat.replace_all(&e.1, regex::NoExpand(&fragment)).into_owned();
                }
            }
        }
    }
}

/// HTTP::setGetVar() for a root-relative CMS link
pub fn set_get_var(name: &str, value: &str, url: &str) -> String {
    let (path, query) = match url.split_once('?') {
        Some((p, q)) => (p.to_string(), crate::control::parse_query(q)),
        None => (url.to_string(), vec![]),
    };
    let mut query = query;
    match query.iter_mut().find(|(k, _)| k == name) {
        Some(e) => e.1 = value.to_string(),
        None => query.push((name.to_string(), value.to_string())),
    }
    // Director::makeRelative() + absolute path: links are root-relative
    let path = if path.starts_with('/') || path.contains("://") { path } else { format!("/{path}") };
    let q: Vec<String> = query.iter().map(|(k, v)| format!("{}={}", rawurlencode(k), rawurlencode(v))).collect();
    format!("{path}?{}", q.join("&"))
}

/// http_build_query() (urlencode())
fn rawurlencode(s: &str) -> String {
    crate::view::dbfield::urlencode(s, false)
}

/// GridField as template scope
pub struct GridFieldRef(pub Rc<GridField>);

impl ViewData for GridFieldRef {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        let gf = &self.0;
        Some(match name {
            "columncount" | "getcolumncount" => Value::Int(gf.column_count() as i64),
            "title" => match &gf.title {
                Some(t) => Value::text(t.as_str()),
                None => Value::Bool(false),
            },
            "name" | "getname" => Value::text(gf.name.as_str()),
            "id" => Value::text(gf.id()),
            _ => return None,
        })
    }
}

/// GridField.default_readonly_components
pub const DEFAULT_READONLY_COMPONENTS: &[&str] = &[
    "SilverStripe\\Forms\\GridField\\GridField_ActionMenu",
    "SilverStripe\\Forms\\GridField\\GridFieldConfig_RecordViewer",
    "SilverStripe\\Forms\\GridField\\GridFieldButtonRow",
    "SilverStripe\\Forms\\GridField\\GridFieldDataColumns",
    "SilverStripe\\Forms\\GridField\\GridFieldDetailForm",
    "SilverStripe\\Forms\\GridField\\GridFieldLazyLoader",
    "SilverStripe\\Forms\\GridField\\GridFieldPageCount",
    "SilverStripe\\Forms\\GridField\\GridFieldPaginator",
    "SilverStripe\\Forms\\GridField\\GridFieldFilterHeader",
    "SilverStripe\\Forms\\GridField\\GridFieldSortableHeader",
    "SilverStripe\\Forms\\GridField\\GridFieldSudoMode",
    "SilverStripe\\Forms\\GridField\\GridFieldToolbarHeader",
    "SilverStripe\\Forms\\GridField\\GridFieldViewButton",
    "SilverStripe\\Forms\\GridField\\GridState_Component",
];

/// SSViewer::get_templates_by_class() + render with an ArrayData scope
pub fn render_with(r: &Renderer, templates: &[&str], scope: Value, overlay: HashMap<String, Value>) -> String {
    match r.engine.find_template(templates, None) {
        Some(t) => r.render_template(&t, scope, overlay),
        None => String::new(),
    }
}

/// A record given as its column values (a DB row, an ArrayData)
pub struct ArrayRecord {
    /// The record's `ID`.
    pub id: i64,
    /// The record's `ClassName`.
    pub class_name: String,
    /// Column values by field name.
    pub fields: Vec<(String, Value)>,
    /// `canView()` result.
    pub can_view: bool,
    /// `canEdit()` result.
    pub can_edit: bool,
    /// `canDelete()` result.
    pub can_delete: bool,
}

impl ArrayRecord {
    /// A record with these values; all permissions granted.
    pub fn new(id: i64, class_name: &str, fields: Vec<(String, Value)>) -> ArrayRecord {
        ArrayRecord { id, class_name: class_name.to_string(), fields, can_view: true, can_edit: true, can_delete: true }
    }
}

impl GridRecord for ArrayRecord {
    fn id(&self) -> i64 {
        self.id
    }

    fn class_name(&self) -> String {
        self.class_name.clone()
    }

    fn field(&self, name: &str) -> Value {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or(Value::Null)
    }

    fn can_view(&self) -> bool {
        self.can_view
    }

    fn can_edit(&self) -> bool {
        self.can_edit
    }

    fn can_delete(&self) -> bool {
        self.can_delete
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A DataObject as a GridField record: `relField()` of a database field cast by its spec, the default
/// permissions (a caller with permission checks wraps the record)
impl GridRecord for DataObject {
    fn id(&self) -> i64 {
        DataObject::id(self)
    }

    fn class_name(&self) -> String {
        self.class().to_string()
    }

    fn field(&self, name: &str) -> Value {
        self.db_object(name).map(|f| crate::orm::data_object_view::db_value(&f)).unwrap_or(Value::Null)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A component known only by its class (its HTML is not ported yet)
pub struct NamedComponent(pub &'static str);

impl GridFieldComponent for NamedComponent {
    fn class(&self) -> &'static str {
        self.0
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(n: i64) -> GridFieldList {
        GridFieldList::ArrayList((1..=n).map(|id| Rc::new(ArrayRecord::new(id, "Some\\Model", vec![])) as Rc<dyn GridRecord>).collect())
    }

    #[test]
    fn array_list_limit_like_array_list() {
        let page = records(40).limit(Some(15), 30);
        assert_eq!(page.ids(), (31..=40).collect::<Vec<_>>());
        assert_eq!(page.count(), 10);
        assert_eq!(records(5).limit(None, 2).ids(), vec![3, 4, 5]);
        // a negative offset is treated as 0
        assert_eq!(records(5).limit(Some(2), -15).ids(), vec![1, 2]);
    }

    #[test]
    fn array_list_by_id() {
        let list = records(3);
        assert!(list.has_id(2));
        assert!(!list.has_id(4));
        assert!(list.as_data_list().is_none());
    }

    #[test]
    fn data_list_without_store_is_empty() {
        let list = GridFieldList::data_list(DataList::create("SilverStripe\\Security\\Member"), |_, o, _| Rc::new(o) as Rc<dyn GridRecord>);
        assert!(list.as_data_list().is_some());
        assert_eq!(list.count(), 0);
        assert!(list.ids().is_empty());
    }
}
