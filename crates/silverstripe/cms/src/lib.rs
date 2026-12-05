//! silverstripe/cms – SiteTree, ContentController, RootURLController/ModelAsController.

pub mod batch_actions;
pub mod controller;
pub mod extensions;
pub mod forms;
pub mod model;
pub mod reports;
pub mod search;
pub mod view;
pub mod controllers;

use controllers::{cms_main, cms_page_edit_controller, cms_page_settings_controller, left_and_main_record_icons_extension};

/// Register the DataObject classes and extensions of silverstripe/cms (and the extensions of
/// versioned / assets they use) with the ORM
pub fn register_orm() {
    use framework::orm::data_object_schema::{register_class, register_extension};
    versioned::versioned::register();
    assets::register_orm();
    register_extension(model::site_tree_link_tracking::CLASS, &model::site_tree_link_tracking::SiteTreeLinkTracking);
    framework::forms::default_form_factory::register_update_cms_fields("SilverStripe\\ORM\\DataObject", model::site_tree_link_tracking::update_cms_fields);
    register_class(&model::site_tree::SPEC, &model::site_tree::SINGLETON);
    register_class(&model::site_tree_link::SPEC, &model::site_tree_link::HOOKS);
    versioned::permissions::register(model::site_tree::CLASS, &batch_actions::SiteTreePermissions);
}

/// Register the page classes of silverstripe/cms (after `Page` of the project is registered)
pub fn register_orm_pages() {
    use framework::orm::data_object_schema::register_class;
    register_class(&model::redirector_page::SPEC, &model::redirector_page::RedirectorPage);
    register_class(&model::virtual_page::SPEC, &model::virtual_page::HOOKS);
}

/// Register the CMS controllers and the admin config of silverstripe/cms (manifest order)
pub fn register_admin() {
    use admin::admin_controller::register;
    // Group::scaffoldFormFieldForHasOne() (the Group tree source is the CMS's)
    framework::forms::form_scaffolder::register_has_one_scaffolder(model::site_tree_settings_fields::GROUP, model::site_tree_settings_fields::scaffold_group_has_one);
    // SiteTree::scaffoldFormFieldForHasOne() and SiteTree::fieldLabels()
    framework::forms::form_scaffolder::register_has_one_scaffolder(model::site_tree::CLASS, model::site_tree_settings_fields::scaffold_site_tree_has_one);
    framework::forms::form_scaffolder::register_field_labels(model::site_tree::CLASS, model::site_tree_settings_fields::site_tree_field_labels);
    framework::forms::form_scaffolder::register_relation_scaffolder(model::site_tree::CLASS, model::site_tree_settings_fields::scaffold_site_tree_relation);
    framework::forms::form_scaffolder::register_relation_scaffolder(model::site_tree_settings_fields::GROUP, model::site_tree_settings_fields::scaffold_group_relation);
    register(&cms_main::CLASS);
    // the history viewer API of silverstripe/versioned-admin calls canView/canEdit/AbsoluteLink of SiteTree
    versioned_admin::controllers::history_viewer_controller::register_record(model::site_tree::CLASS, &model::site_tree_history::HISTORY);
    // _config/linktracking.yml: SiteTreeLinkTracking, the `LinkTracking` many_many of every DataObject
    framework::orm::data_object_schema::register_data_object_many_many_through(framework::orm::data_object_schema::ThroughSpec {
        name: "LinkTracking",
        through: model::site_tree_link::CLASS,
        from: "Parent",
        to: "Linked",
    });
    framework::forms::form_scaffolder::register_data_object_many_many("LinkTracking", model::site_tree::CLASS);
    // SiteTreeLinkTracking: the `LinkTracking` many_many of every DataObject (findAllRelatedData())
    admin::related_data::register_through(admin::related_data::Through {
        component: "LinkTracking",
        through_class: model::site_tree_link::CLASS,
        to: "Linked",
        to_class: model::site_tree::CLASS,
    });
    // the "Used on" table of a file lists the pages that use it
    admin::forms::used_on_table::register_usage_record(model::site_tree::CLASS, &model::site_tree_history::USAGE);
    framework::security::permission::register_provider(cms_main::provide_permissions);
    framework::security::permission::register_provider(cms_main::site_tree_permissions);
    // Report subclasses of cms/code/Reports
    crate::reports::register();
    model::site_tree_cms_fields::register_cms_fields(model::virtual_page::CLASS, model::virtual_page::get_cms_fields);
    model::site_tree_cms_fields::register_scaffold_fields(model::redirector_page::CLASS, model::redirector_page::scaffold_fields);
    model::site_tree_cms_fields::register_cms_fields(model::redirector_page::CLASS, model::redirector_page::get_cms_fields);
    register(&cms_page_edit_controller::CLASS);
    register(&cms_page_settings_controller::CLASS);
    // _config/adminpanels.yml: AdminRootController.default_panel
    admin::admin_root_controller::set_default_panel(cms_main::CMS_MAIN);
    // _config/config.yml: ModalController.link_modal_form_factories
    admin::modal_controller::register_field_action(forms::anchor_selector_field::field_action);
    admin::modal_controller::add_link_modal_form_factories(&[("editorInternalLink", &forms::internal_link_form_factory::InternalLinkFormFactory), ("editorAnchorLink", &forms::anchor_link_form_factory::AnchorLinkFormFactory)]);
    // _config/scripts.yml: LeftAndMain extra_requirements_*
    admin::left_and_main::add_extra_requirements(
        &["silverstripe/cms: client/dist/js/bundle.js", "silverstripe/cms: client/dist/js/SilverStripeNavigator.js"],
        &["silverstripe/cms: client/dist/styles/bundle.css"],
        &[],
    );
    // LeftAndMain extensions
    admin::left_and_main::add_on_init_extension(left_and_main_record_icons_extension::on_init);
    // SilverStripeNavigatorItem subclasses
    admin::navigator::silver_stripe_navigator_item::register_item(
        controllers::silver_stripe_navigator_item_cms_link::CLASS,
        controllers::silver_stripe_navigator_item_cms_link::SilverStripeNavigatorItemCMSLink::create,
    );
}
