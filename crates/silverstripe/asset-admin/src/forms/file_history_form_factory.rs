//! `SilverStripe\AssetAdmin\Forms\FileHistoryFormFactory` – the readonly form of one version of a file: the
//! version's specs (version, saved / published time, size, status) and its Title, Name and Path.

use std::rc::Rc;

use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken, MERGE_AS_INTERNAL_VALUE};
use framework::forms::form_field::rc;
use framework::forms::literal_field::LiteralField;
use framework::forms::readonly_field::ReadonlyField;
use framework::forms::validation::required_fields_validator::RequiredFieldsValidator;
use framework::php_serialize::PhpValue;
use framework::view::dbfield::{date_method, parse_date, raw2xml};

use super::asset_form_factory::{AssetRecord, Context};
use super::file_form_factory;

/// The PHP class name of FileHistoryFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\FileHistoryFormFactory";
const ASSET_ADMIN: &str = "SilverStripe\\AssetAdmin\\Controller\\AssetAdmin";

/// FileHistoryFormFactory::getSpecsMarkup()
fn get_specs_markup(cx: &Context, record: &AssetRecord) -> Option<String> {
    if record.file.id <= 0 {
        return None;
    }
    let obj = &record.obj;
    let version_tag = format!("<span class=\"badge badge-info text-bg-info\">v.{}</span>", obj.get_field("Version").to_php_string());
    let last_edited = obj.get_field("LastEdited").to_php_string();
    let ago = parse_date(&last_edited).and_then(|d| date_method(&d, true, "ago", &[], cx.r)).map(|v| v.raw(cx.r)).unwrap_or_default();
    let label = if obj.get_field("WasPublished").truthy() { cx.t(&format!("{CLASS}.PUBLISHED"), "Published") } else { cx.t(&format!("{CLASS}.SAVED"), "Saved") };
    let ago_tag = format!("{label} <time class=\"relative-time\" title=\"{}\">{}</time>", raw2xml(&last_edited), raw2xml(&ago));
    let size = record.file.size(&cx.store().base_path).unwrap_or_default();
    Some(format!("<div class=\"editor__specs\">{version_tag} {ago_tag}, {size} {}</div>", file_form_factory::get_status_flag_markup(cx, record)))
}

/// AssetFormFactory::getPath(): the parent folder's filename, `/` at the top level
fn get_path(cx: &Context, record: &AssetRecord) -> PhpValue {
    if record.file.parent_id == 0 {
        return PhpValue::str("/");
    }
    let ds = cx.store();
    match framework::orm::data_object::DataObject::get_by_id(ds, assets::FILE_CLASS, record.file.parent_id).ok().flatten() {
        Some(parent) => PhpValue::Str(assets::file::get_filename(ds, &parent)),
        // `$record->Parent()` of a missing parent is an empty Folder: its generated filename `/`
        None => PhpValue::str("/"),
    }
}

/// FileHistoryFormFactory::getForm(): the fields of the version, no actions, readonly
pub fn get_form(cx: &Context, record: &AssetRecord, name: &str, form_action: &str) -> Rc<Form> {
    let title = cx.t("SilverStripe\\Assets\\File.db_Title", "Title");
    // File::fieldLabel('Filename'): no such db field, the label of the name
    let filename = "Filename".to_string();
    let specs = get_specs_markup(cx, record);
    let fields = FieldList::new(vec![
        rc(specs.as_deref().map_or_else(|| LiteralField::new_null("FileSpecs"), |s| LiteralField::new("FileSpecs", s))),
        rc(ReadonlyField::new("Title", Some(PhpValue::Str(title)), PhpValue::Null)),
        rc(ReadonlyField::new("Name", Some(PhpValue::Str(filename)), PhpValue::Null)),
        rc(ReadonlyField::new("Path", Some(PhpValue::Str(cx.t(&format!("{ASSET_ADMIN}.PATH"), "Path"))), get_path(cx, record))),
    ]);
    // FileFormFactory::getValidator() without RequireLinkText
    let validator = RequiredFieldsValidator::new(&["Name"]);
    let token = SecurityToken { name: "SecurityID".into(), value: cx.lam.st.security_id.clone() };
    let form = Form::new(&[], name, Some(fields), Some(FieldList::new(vec![])), Some(Box::new(validator)), Some(token));
    form.set_form_action(form_action);
    let data = record.obj.record();
    form.load_data_from(&PhpValue::assoc(data.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()), MERGE_AS_INTERNAL_VALUE, &[]);
    form.add_extra_class("form--fill-height form--padded");
    form.make_readonly();
    form
}
