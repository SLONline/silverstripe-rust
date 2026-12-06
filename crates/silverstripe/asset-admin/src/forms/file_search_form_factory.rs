//! `SilverStripe\AssetAdmin\Forms\FileSearchFormFactory` – the advanced search of the Files section: file type,
//! the last changed range and "current folder only" (the name is part of the Search.js component).

use std::rc::Rc;

use framework::forms::checkbox_field::CheckboxField;
use framework::forms::date_field::DateField;
use framework::forms::dropdown_field::DropdownField;
use framework::forms::field_group::FieldGroup;
use framework::forms::field_list::FieldList;
use framework::forms::form::Form;
use framework::forms::form_field::rc;
use framework::php_serialize::PhpValue;

use super::asset_form_factory::Context;

/// The PHP class name of FileSearchFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\FileSearchFormFactory";
const ASSET_ADMIN: &str = "SilverStripe\\AssetAdmin\\Controller\\AssetAdmin";

/// FileSearchFormFactory::getForm(): no actions and no security token (it is not posted back)
pub fn get_form(cx: &Context, name: &str, form_action: &str) -> Rc<Form> {
    let t = |k: &str, d: &str| PhpValue::Str(cx.t(k, d));
    let categories = PhpValue::assoc(vec![
        ("ARCHIVE", t(&format!("{ASSET_ADMIN}.AppCategoryArchive"), "Archive")),
        ("AUDIO", t(&format!("{ASSET_ADMIN}.AppCategoryAudio"), "Audio")),
        ("DOCUMENT", t(&format!("{ASSET_ADMIN}.AppCategoryDocument"), "Document")),
        ("IMAGE", t(&format!("{ASSET_ADMIN}.AppCategoryImage"), "Image")),
        ("VIDEO", t(&format!("{ASSET_ADMIN}.AppCategoryVideo"), "Video")),
    ]);
    let mut type_dropdown = DropdownField::new("appCategory", Some(t(&format!("{ASSET_ADMIN}.Filetype"), "File type")), categories, PhpValue::Null);
    type_dropdown.single_select_field.set_empty_string(&cx.t("SilverStripe\\ORM\\FieldType\\DBEnum.ANY", "Any"));
    let limit = CheckboxField::new("currentFolderOnly", Some(t(&format!("{ASSET_ADMIN}.CurrentFolderOnly"), "Limit to current folder and its sub-folders?")), PhpValue::Null);
    let date_from = DateField::new("lastEditedFrom", Some(t("SilverStripe\\CMS\\Search\\SearchForm.FILTERDATEFROM", "From")), PhpValue::Null);
    let date_to = DateField::new("lastEditedTo", Some(t("SilverStripe\\CMS\\Search\\SearchForm.FILTERDATETO", "To")), PhpValue::Null);
    let last_edited = cx.t(&format!("{ASSET_ADMIN}.LASTEDIT"), "Last changed");
    let mut date_group = FieldGroup::new(Some(&last_edited), vec![rc(date_from), rc(date_to)]);
    date_group.composite_field.form_field.name = "LastChanged".into();
    let fields = FieldList::new(vec![rc(type_dropdown), rc(date_group), rc(limit)]);
    let form = Form::new(&[], name, Some(fields), Some(FieldList::new(vec![])), None, None);
    form.set_form_action(form_action);
    form.disable_security_token();
    form.add_extra_class("form--no-dividers");
    form
}
