//! `SilverStripe\SessionManager\Jobs\GarbageCollectionJob`: the daily queued job of the garbage collection.
//! The PHP class is only defined when symbiote/silverstripe-queuedjobs is installed; the reference project has
//! no queued jobs, so queueing is a no-op here and process() runs the collection directly.

use framework::orm::DataStore;
use framework::view::i18n::Translator;

use crate::services::garbage_collection_service::GarbageCollectionService;

/// GarbageCollectionJob.seconds_between_jobs
pub const SECONDS_BETWEEN_JOBS: i64 = 86400;

/// `GarbageCollectionJob`.
pub struct GarbageCollectionJob;

impl GarbageCollectionJob {
    /// getTitle()
    pub fn get_title(&self, t: &Translator) -> String {
        t.t("SilverStripe\\SessionManager\\Jobs\\GarbageCollectionJob.TITLE", "Session manager garbage collection", &[])
    }

    /// process(): queues the next run, then collects
    pub fn process(&self, store: &DataStore) {
        self.queue_next_job();
        GarbageCollectionService.collect(store);
    }

    /// requireDefaultJob(): queues the job unless one is new, initialising or running
    pub fn require_default_job(&self) {
        self.queue_next_job();
    }

    /// queueNextJob(): QueuedJobService (not installed)
    fn queue_next_job(&self) {}
}
