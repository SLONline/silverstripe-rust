//! silverstripe/admin – the CMS shell (LeftAndMain), its menu, client config and the admin route.

pub mod admin_controller;
pub mod admin_root_controller;
pub mod batch_actions_form;
pub mod cms_batch_action;
pub mod cms_batch_action_handler;
pub mod cms_menu;
pub mod cms_menu_item;
pub mod cms_profile_controller;
pub mod form_schema_controller;
pub mod forms;
pub mod left_and_main;
pub mod modal_controller;
pub mod model_admin;
pub mod navigator;
pub mod related_data;
pub mod security_admin;
pub mod single_record_admin;
pub mod sudo_mode_controller;
pub mod template_globals;

pub use admin_controller::{AdminClass, AdminRequest, RequiredPermissionCodes};
pub use admin_root_controller::AdminRootController;

/// Register the classes of silverstripe/admin (manifest order: ClassInfo::subclassesFor() of the
/// admin module)
pub fn register() {
    use admin_controller::register as r;
    r(&admin_controller::ADMIN_CLASS);
    r(&form_schema_controller::CLASS);
    r(&left_and_main::CLASS);
    r(&sudo_mode_controller::CLASS);
    r(&modal_controller::CLASS);
    r(&model_admin::CLASS);
    r(&single_record_admin::CLASS);
    r(&security_admin::CLASS);
    r(&cms_profile_controller::CLASS);
    // PermissionProvider implementors
    framework::security::permission::register_provider(left_and_main::provide_permissions);
    framework::security::permission::register_provider(security_admin::provide_permissions);
    // SilverStripeNavigatorItem subclasses
    navigator::silver_stripe_navigator_item::register_item(
        navigator::silver_stripe_navigator_item_unversioned::CLASS,
        navigator::silver_stripe_navigator_item_unversioned::SilverStripeNavigatorItemUnversioned::create,
    );
}
