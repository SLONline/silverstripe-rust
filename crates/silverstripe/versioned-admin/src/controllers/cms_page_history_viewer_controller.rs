//! `SilverStripe\VersionedAdmin\Controllers\CMSPageHistoryViewerController` (versioned-admin/src/Controllers/CMSPageHistoryViewerController.php)

use std::rc::Rc;

use admin::admin_controller::{AdminClass, RequiredPermissionCodes};
use admin::left_and_main::LeftAndMain;
use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::hidden_field::HiddenField;
use framework::forms::legacy::Form;
use framework::orm::data_object::DataObject;
use framework::orm::data_object_schema::DataObjectSchema;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::controllers::history_viewer_controller::record_methods;
use crate::forms::history_viewer_field::{HistoryViewerField, HistoryViewerSource};

/// The PHP class name of CMSPageHistoryViewerController.
pub const CMS_PAGE_HISTORY_VIEWER_CONTROLLER: &str = "SilverStripe\\VersionedAdmin\\Controllers\\CMSPageHistoryViewerController";

/// CMSMain (silverstripe/cms; versioned-admin depends on admin only, so the parent is named)
const CMS_MAIN: &str = "SilverStripe\\CMS\\Controllers\\CMSMain";

/// The admin class of the page history section (`admin/pages/history`).
pub static CLASS: AdminClass = AdminClass {
    class: CMS_PAGE_HISTORY_VIEWER_CONTROLLER,
    parent: CMS_MAIN,
    url_segment: Some("pages/history"),
    url_rule: "/$Action/$ID/$VersionID/$OtherVersionID",
    url_priority: 43,
    menu_title: Some("Pages"),
    menu_priority: 10.0,
    menu_icon_class: Some("font-icon-sitemap"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_CMSMain"]),
    ignore_menuitem: true,
    model_class: Some("SilverStripe\\CMS\\Model\\SiteTree"),
    lookup: Some(lookup),
    edit_form: Some(edit_form),
    record_edit_form: Some(record_edit_form),
    ..AdminClass::BASE
};

/// The nearest ancestor's hook (`parent::`)
fn parent_hook<T>(hook: impl Fn(&AdminClass) -> Option<T>) -> Option<T> {
    CLASS.ancestry().iter().rev().skip(1).find_map(|c| hook(c))
}

/// getEditForm() without a record: parent::getEditForm() with the history viewer class
fn edit_form(c: &Rc<LeftAndMain>, r: &Renderer) -> Form {
    let mut form = match parent_hook(|k| k.edit_form) {
        Some(f) => f(c, r),
        None => c.empty_form(),
    };
    form.add_extra_class("history-viewer__form");
    form
}

/// getEditForm(): parent::getEditForm() (CMSMain) without the default CMS preview, its fields replaced by the
/// record ID and a standalone HistoryViewerField
fn record_edit_form(c: &Rc<LeftAndMain>, r: &Renderer) -> Option<Rc<framework::forms::form::Form>> {
    let form = parent_hook(|k| k.record_edit_form)?(c, r)?;
    form.add_extra_class("history-viewer__form");
    // Disable default CMS preview
    form.remove_extra_class("cms-previewable");
    let id = c.current_record_id()?;
    let class = form
        .fields()
        .data_field_by_name("ClassName")
        .map(|f| f.borrow().get_value().to_php_string())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "SilverStripe\\CMS\\Model\\SiteTree".into());
    let methods = record_methods(&class);
    let mut record = DataObject::create(&c.st.store, &class);
    record.set_field("ID", PhpValue::Int(id));
    let source = HistoryViewerSource {
        record_id: id,
        record_class: class.clone(),
        record_class_singular_name: methods.map(|m| m.i18n_singular_name(r.engine, &class)).unwrap_or_default(),
        context_key: DataObjectSchema::base_data_table(&class),
        // SiteTree is CMSPreviewable
        is_previewable: true,
        is_revertable: methods.is_some_and(|m| m.can_edit(&c.st, &record)),
    };
    let mut viewer = HistoryViewerField::new("PageHistory", Some(source));
    viewer.form_field.extra_classes.push("history-viewer--standalone".into());
    let fields = FieldList::new(vec![rc(HiddenField::new("ID", None, PhpValue::Int(id))), rc(viewer)]);
    form.set_fields(fields);
    form.fields().set_form(&form);
    Some(form)
}

/// getTabIdentifier()
fn lookup(_c: &Rc<LeftAndMain>, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
    match name {
        "tabidentifier" | "gettabidentifier" => Some(Value::text("history")),
        _ => None,
    }
}
