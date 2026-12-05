//! SilverStripe\Dev\Tasks

pub mod cleanup_test_databases_task;
pub mod i18n_text_collector_task;

/// TaskRunner registration of the framework's BuildTasks
pub fn register() {
    use crate::dev::task_runner::TaskRunner;
    TaskRunner::register(|| Box::new(cleanup_test_databases_task::CleanupTestDatabasesTask));
    TaskRunner::register(|| Box::new(i18n_text_collector_task::i18nTextCollectorTask));
}
