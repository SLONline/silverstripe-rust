//! The FormField side of `SilverStripe\Forms\GridField\GridField`: a GridField placed in a FieldList
//! (e.g. by getCMSFields(), like Group's Members list).
//!
//! The Rust [`GridField`] is built for a known form (HTML ID and action) and request, so this field keeps
//! what `GridField::create($name, $title, $list, $config)` was given and builds the GridField when it is
//! rendered, from its form (Form::FormName(), FormRequestHandler::Link()) and the current request.
//! performReadonlyTransformation() is GridField::performReadonlyTransformation(): a readonly copy whose
//! config keeps only the readonly components.

use std::rc::Rc;

use super::form_field::{self, FieldRc, FormField, FormFieldTrait, Props};
use super::form_request_handler::FormRequestHandler;
use super::grid_field::grid_field::{GridField, GridFieldComponent, GridList, GridModel, GridRecord, GRID_FIELD};
use crate::control::parse_query;
use crate::php_serialize::PhpValue;
use crate::view::render::{with_current, Renderer};

const ANCESTRY: &[&str] = &[GRID_FIELD, form_field::FORM_FIELD];

thread_local! {
    /// SessionStore::save() of the GridField_FormActions rendered by these fields (the controller writes them
    /// to the session)
    static SESSION_WRITES: std::cell::RefCell<Vec<(String, PhpValue)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The GridField_FormAction states that rendered GridFieldFormFields store in the session
pub fn take_session_writes() -> Vec<(String, PhpValue)> {
    SESSION_WRITES.with(|w| std::mem::take(&mut *w.borrow_mut()))
}

/// A GridField placed in a FieldList: keeps the arguments of `GridField::create()` and builds the GridField when
/// rendered.
#[derive(Clone)]
pub struct GridFieldFormField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// What the GridField needs to know about its model class.
    pub model: GridModel,
    /// The records of the GridField's list.
    pub list: Vec<Rc<dyn GridRecord>>,
    /// the ORM list behind `list`
    pub list_source: Option<GridList>,
    /// the GridFieldConfig's components
    pub components: Vec<Rc<dyn GridFieldComponent>>,
    /// GridFieldStateManager::getStateKey(): the number of GridFieldDetailForm_ItemRequest controllers
    /// around the form (1 for a list in an item edit form)
    pub state_level: usize,
    /// how many times performReadonlyTransformation() copied the field (each copy clones the state)
    pub readonly_copies: usize,
    /// GridField::index(): the GridState posted with the request (`$name[GridState]`)
    pub posted_state: Option<String>,
    /// GridField::index(): the X-Pjax header of the request of this field
    pub pjax_header: Option<String>,
}

impl GridFieldFormField {
    /// GridField::create($name, $title, $list, $config)
    pub fn new(name: &str, title: Option<PhpValue>, model: GridModel, list: Vec<Rc<dyn GridRecord>>, components: Vec<Rc<dyn GridFieldComponent>>) -> GridFieldFormField {
        GridFieldFormField { form_field: FormField::new(name, title), model, list, list_source: None, components, state_level: 0, readonly_copies: 0, posted_state: None, pjax_header: None }
    }

    /// The GridField of this field in its form
    pub fn grid_field(&self) -> Rc<GridField> {
        let form = self.form_field.get_form();
        let (form_id, action, requires_sudo) = match &form {
            Some(f) => (f.form_name(), FormRequestHandler::link_for(f, None).unwrap_or_default(), f.get_form_requires_sudo_mode()),
            None => (String::new(), String::new(), false),
        };
        let mut gf = GridField::new(&self.form_field.name, &form_id, &action, self.model.clone(), self.list.clone(), self.components.clone());
        gf.title = match &self.form_field.title {
            PhpValue::Str(t) if !t.is_empty() => Some(t.clone()),
            _ => None,
        };
        for c in form_field::split_ws(&self.form_field.extra_classes.join(" ")) {
            gf.add_extra_class(&c);
        }
        gf.state_level = self.state_level;
        gf.list_source = self.list_source.clone();
        gf.in_tab_set = is_in_tab_set(self.as_dyn());
        gf.request_vars = with_current(|_, req| parse_query(req.query.as_deref().unwrap_or(""))).unwrap_or_default();
        // the form's controller (the item request) was not routed by an `$Action` param
        gf.request_has_action = false;
        gf.form_requires_sudo_mode = requires_sudo;
        // a form that requires sudo mode is one whose session is not in sudo mode
        gf.sudo_mode_active = !requires_sudo;
        // performReadonlyTransformation(): `$copy = clone $this; $copy->setReadonly(true);` – the clone of an
        // initialised state turns its nested GridState_Data into arrays (GridState_Data::__clone() keeps
        // toArray()), so their values all count as changes
        for copy in 0..self.readonly_copies {
            if copy > 0 {
                gf.with_state(|s| {
                    for (k, v) in s.to_array() {
                        s.set(&k, v);
                    }
                });
            }
            gf.set_readonly(true);
        }
        if self.readonly_copies > 0 {
            gf.perform_readonly_transformation();
        }
        gf.pjax_header = self.pjax_header.clone();
        if let Some(state) = &self.posted_state {
            gf.set_state_value(state);
        }
        Rc::new(gf)
    }
}

/// GridFieldLazyLoader::isInTabSet(): a container field of exactly the TabSet class (subclasses might not have
/// the JS to lazy load)
fn is_in_tab_set(field: &dyn FormFieldTrait) -> bool {
    let Some(container) = field.get_container_field_list().and_then(|l| l.get_container_field()) else { return false };
    let c = container.borrow();
    c.class_ancestry()[0] == super::tab_set::TAB_SET || is_in_tab_set(c.as_dyn())
}

impl FormFieldTrait for GridFieldFormField {
    /// GridField::saveInto(): handleSave() of the GridField_SaveHandler components
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        for component in &self.components {
            component.handle_save(self, ds, record)?;
        }
        Ok(())
    }
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// GridField::FieldHolder()
    fn field_holder(&self, r: &Renderer, _props: Props) -> String {
        let gf = self.grid_field();
        let html = gf.field_holder(r);
        let writes: Vec<_> = gf.session_writes.borrow_mut().drain(..).collect();
        SESSION_WRITES.with(|w| w.borrow_mut().extend(writes));
        html
    }
    /// GridField::Field()
    fn field(&self, r: &Renderer, props: Props) -> String {
        self.field_holder(r, props)
    }
    /// GridField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        let mut copy = self.clone();
        copy.form_field.readonly = true;
        copy.readonly_copies += 1;
        form_field::rc(copy)
    }
}
