//! silverstripe/versioned-admin – Archive section and the React history viewer.

pub mod archive_admin;
pub mod controllers;
pub mod extensions;
pub mod forms;
pub mod navigator;

/// Register the CMS controllers and the LeftAndMain config of silverstripe/versioned-admin
pub fn register() {
    admin::admin_controller::register(&controllers::history_viewer_controller::CLASS);
    admin::admin_controller::register(&archive_admin::CLASS);
    admin::admin_controller::register(&controllers::cms_page_history_viewer_controller::CLASS);
    // _config/config.yml: UsedOnTable extensions (UsedOnTableExtension::updateUsageExcludedClasses())
    admin::forms::used_on_table::register_excluded_class("SilverStripe\\Versioned\\ChangeSetItem");
    // SilverStripeNavigatorItem subclasses
    use admin::navigator::silver_stripe_navigator_item::register_item;
    use navigator::*;
    register_item(silver_stripe_navigator_item_archive_link::CLASS, silver_stripe_navigator_item_archive_link::SilverStripeNavigatorItemArchiveLink::create);
    register_item(silver_stripe_navigator_item_live_link::CLASS, silver_stripe_navigator_item_live_link::SilverStripeNavigatorItemLiveLink::create);
    register_item(silver_stripe_navigator_item_stage_link::CLASS, silver_stripe_navigator_item_stage_link::SilverStripeNavigatorItemStageLink::create);
    // _config/requirements.yml: LeftAndMain extra_requirements_*
    admin::left_and_main::add_extra_requirements(
        &["silverstripe/versioned-admin:client/dist/js/bundle.js"],
        &["silverstripe/versioned-admin:client/dist/styles/bundle.css"],
        &[],
    );
}
