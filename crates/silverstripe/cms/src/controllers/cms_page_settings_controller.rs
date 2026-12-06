//! `SilverStripe\CMS\Controllers\CMSPageSettingsController` (cms/code/Controllers/CMSPageSettingsController.php)

use std::rc::Rc;

use admin::admin_controller::{AdminClass, RequiredPermissionCodes};
use admin::left_and_main::LeftAndMain;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::controllers::cms_main::CMS_MAIN;

/// The PHP class name of CMSPageSettingsController.
pub const CMS_PAGE_SETTINGS_CONTROLLER: &str = "SilverStripe\\CMS\\Controllers\\CMSPageSettingsController";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: CMS_PAGE_SETTINGS_CONTROLLER,
    parent: CMS_MAIN,
    url_segment: Some("pages/settings"),
    url_priority: 42,
    menu_title: Some("Pages"),
    menu_priority: 10.0,
    menu_icon_class: Some("font-icon-sitemap"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_CMSMain"]),
    ignore_menuitem: true,
    model_class: Some("SilverStripe\\CMS\\Model\\SiteTree"),
    lookup: Some(lookup),
    record_edit_form: Some(record_edit_form),
    ..AdminClass::BASE
};

/// CMSPageSettingsController::getEditForm(): the record's getSettingsFields()
fn record_edit_form(c: &Rc<LeftAndMain>, r: &Renderer) -> Option<Rc<framework::forms::form::Form>> {
    crate::controllers::cms_main::record_edit_form_with(c, r, true)
}

/// getTabIdentifier()
fn lookup(_c: &Rc<LeftAndMain>, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
    match name {
        "tabidentifier" | "gettabidentifier" => Some(Value::text("settings")),
        _ => None,
    }
}
