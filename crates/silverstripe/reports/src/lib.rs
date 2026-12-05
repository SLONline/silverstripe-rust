//! silverstripe/reports – the Reports section and the external links checker controller.

pub mod external_links;
pub mod report;
pub mod report_admin;
pub mod report_wrapper;
pub mod security_report;
pub mod side_report_view;
pub mod side_report_wrapper;
pub mod site_wide_content_report;

/// TaskRunner registration of the module's BuildTasks
pub fn register_tasks() {
    framework::dev::task_runner::TaskRunner::register(|| Box::new(external_links::tasks::check_external_links_task::CheckExternalLinksTask));
}

/// Register the CMS controllers of silverstripe/reports (manifest order)
pub fn register() {
    external_links::model::register();
    admin::admin_controller::register(&external_links::controllers::cms_external_links_controller::CLASS);
    admin::admin_controller::register(&report_admin::CLASS);
    framework::security::permission::register_provider(report_admin::provide_permissions);
    // Report subclasses (BrokenExternalLinksReport: canView() is false without queuedjobs)
    report::register(&external_links::reports::broken_external_links_report::CLASS);
    report::register(&site_wide_content_report::reports::sitewide_content_report::CLASS);
    report::register(&security_report::reports::user_security_report::CLASS);
}
