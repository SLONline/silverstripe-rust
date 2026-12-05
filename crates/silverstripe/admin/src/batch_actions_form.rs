//! LeftAndMain::BatchActionsForm() (admin/code/LeftAndMain.php) with the actions of
//! CMSBatchActionHandler::batchActionList().
//!
//! The DropdownField is rendered here through its templates until the forms port provides it.

use std::collections::HashMap;
use std::rc::Rc;

use framework::array_data::ArrayData;
use framework::forms::{FieldKind, Form, FormField};
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value, ViewData};

use crate::left_and_main::{LeftAndMain, LEFT_AND_MAIN};

/// A DropdownField without title (FormField::FieldHolder() / DropdownField::Field())
struct DropdownFieldView {
    id: String,
    name: String,
    attributes: Vec<(String, String)>,
    options: Vec<(String, String)>,
}

impl DropdownFieldView {
    /// FormField::extraClass(): Type() + no-label marker
    fn extra_class(&self) -> String {
        "dropdown form-group--no-label".into()
    }

    fn attributes_html(&self) -> String {
        let mut attrs: Vec<(String, String)> =
            vec![("name".into(), self.name.clone()), ("class".into(), self.extra_class()), ("id".into(), self.id.clone())];
        attrs.extend(self.attributes.iter().cloned());
        attrs.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}=\"{}\"", raw2xml(v))).collect::<Vec<_>>().join(" ")
    }

    fn render(self: &Rc<Self>, template: &str, r: &Renderer) -> String {
        match r.engine.find_template(&[template], None) {
            Some(t) => r.render_template(&t, Value::Obj(self.clone()), HashMap::new()),
            None => String::new(),
        }
    }
}

impl ViewData for DropdownFieldView {
    fn lookup(&self, name: &str, _args: &[Value], r: &Renderer) -> Option<Value> {
        Some(match name {
            "id" => Value::text(self.id.as_str()),
            "holderid" => Value::text(format!("{}_Holder", self.id)),
            "name" => Value::text(self.name.as_str()),
            "extraclass" => Value::text(self.extra_class()),
            "attributeshtml" | "getattributeshtml" => Value::html(self.attributes_html()),
            "field" => {
                let me = Rc::new(DropdownFieldView {
                    id: self.id.clone(),
                    name: self.name.clone(),
                    attributes: self.attributes.clone(),
                    options: self.options.clone(),
                });
                Value::html(me.render("SilverStripe\\Forms\\DropdownField", r).trim())
            }
            "options" => Value::List(Rc::new(
                self.options
                    .iter()
                    .map(|(v, t)| {
                        ArrayData::new([
                            ("Value", Value::text(v.as_str())),
                            ("Title", Value::text(t.as_str())),
                            ("Selected", Value::Bool(false)),
                            ("Disabled", Value::Bool(false)),
                        ])
                        .value()
                    })
                    .collect(),
            )),
            "title" | "message" | "description" | "righttitle" => Value::Null,
            _ => return None,
        })
    }
}

/// LeftAndMain::BatchActionsForm(): `actions` are the (Link, Title) pairs of batchActionList(),
/// `parameters` the LeftAndMainBatchActionsExtension LiteralField inserted after the dropdown
pub fn batch_actions_form(lam: &Rc<LeftAndMain>, actions: &[(String, String)], parameters: Option<String>, r: &Renderer) -> Form {
    const NAME: &str = "Form_BatchActionsForm";
    let engine = r.engine;
    let placeholder = engine.translate(&format!("{LEFT_AND_MAIN}.DropdownBatchActionsDefault"), "Choose an action...");
    let mut options = vec![("-1".to_string(), placeholder.clone())];
    options.extend(actions.iter().cloned());
    let dropdown = Rc::new(DropdownFieldView {
        id: format!("{NAME}_Action"),
        name: "Action".into(),
        attributes: vec![("autocomplete".into(), "off".into()), ("data-placeholder".into(), placeholder)],
        options,
    });
    let holder = dropdown.render("SilverStripe\\Forms\\FormField_holder", r);
    let mut fields = vec![
        FormField::new(FieldKind::Hidden, "csvIDs", None, None, NAME),
        FormField::literal("Action", &holder),
    ];
    if let Some(p) = parameters {
        fields.push(FormField::literal("BatchActionParameters", &p));
    }
    fields.push(FormField::new(FieldKind::Hidden, "SecurityID", None, Some(&lam.st.security_id), NAME));
    let go = engine.translate(&format!("{LEFT_AND_MAIN}.SUBMIT_BUTTON_LABEL"), "Go");
    let submit = FormField::new(FieldKind::Action, "submit", Some(&go), None, NAME).add_extra_class("btn-outline-secondary");
    let mut form = Form::new(&["SilverStripe\\Forms\\Form"], NAME, &lam.link("BatchActionsForm"), fields, vec![submit]);
    form.add_extra_class("cms-batch-actions form--no-dividers");
    form.controller = Some(lam.value());
    form
}
