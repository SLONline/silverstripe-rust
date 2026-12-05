//! silverstripe/session-manager parts that live in the framework crate (there is no session-manager
//! crate yet for these tasks; the LoginSession model is in the session-manager crate)

pub mod services;
pub mod tasks;

/// TaskRunner registration of the module's BuildTasks
pub fn register_tasks() {
    use crate::dev::task_runner::TaskRunner;
    TaskRunner::register(|| Box::new(tasks::garbage_collection_task::GarbageCollectionTask));
    TaskRunner::register(|| Box::new(tasks::invalidate_all_sessions_task::InvalidateAllSessionsTask));
}
