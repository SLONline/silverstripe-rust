//! `SilverStripe\CMS\Controllers\CMSPageEditController` (cms/code/Controllers/CMSPageEditController.php)

use admin::admin_controller::{AdminClass, RequiredPermissionCodes};

use crate::controllers::cms_main::CMS_MAIN;

/// The PHP class name of CMSPageEditController.
pub const CMS_PAGE_EDIT_CONTROLLER: &str = "SilverStripe\\CMS\\Controllers\\CMSPageEditController";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: CMS_PAGE_EDIT_CONTROLLER,
    parent: CMS_MAIN,
    url_segment: Some("pages/edit"),
    url_priority: 41,
    menu_title: Some("Pages"),
    menu_priority: 10.0,
    menu_icon_class: Some("font-icon-sitemap"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_CMSMain"]),
    ignore_menuitem: true,
    model_class: Some("SilverStripe\\CMS\\Model\\SiteTree"),
    ..AdminClass::BASE
};
