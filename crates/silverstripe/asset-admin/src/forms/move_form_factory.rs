//! `SilverStripe\AssetAdmin\Forms\MoveFormFactory` – the form moving files and folders to a folder (context
//! `FolderID`): a folder TreeDropdownField titled by Filename and the "Move" action.

use std::rc::Rc;

use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken};
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FormFieldTrait};
use framework::forms::tree_dropdown_field::TreeDropdownField;
use framework::php_serialize::PhpValue;

use super::asset_form_factory::Context;
use super::folder_tree_source::FolderTreeSource;

/// The PHP class name of MoveFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\MoveFormFactory";

/// MoveFormFactory::getForm(): `$context['FolderID']` is the folder ID (cast to int)
pub fn get_form(cx: &Context, name: &str, folder_id: i64, form_action: &str) -> Rc<Form> {
    let mut folder = TreeDropdownField::new(
        "FolderID",
        Some(PhpValue::Str(cx.t(&format!("{CLASS}.CHOOSEFOLDER"), "Choose a folder"))),
        assets::FOLDER_CLASS,
        Rc::new(FolderTreeSource::new(cx.lam.st.clone(), cx.e())),
    );
    folder.set_value(PhpValue::Int(folder_id));
    folder.title_field = "Filename".into();
    let mut action = FormAction::new("move", &cx.t(&format!("{CLASS}.MOVE"), "Move"));
    action.icon = Some("folder-move".into());
    action.base_mut().add_extra_class("btn-primary");
    let token = SecurityToken { name: "SecurityID".into(), value: cx.lam.st.security_id.clone() };
    let form = Form::new(&[], name, Some(FieldList::new(vec![rc(folder)])), Some(FieldList::new(vec![rc(action)])), None, Some(token));
    form.set_form_action(form_action);
    form.add_extra_class("form--no-dividers");
    form
}
