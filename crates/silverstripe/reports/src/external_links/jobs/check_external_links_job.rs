//! `SilverStripe\Reports\ExternalLinks\Jobs\CheckExternalLinksJob` – the queued job that checks the next page
//! of the latest track (symbiote/silverstripe-queuedjobs is not installed: nothing queues it)

use framework::orm::data_object::OrmError;
use framework::orm::DataStore;
use framework::poly_execution::poly_output::{Format, PolyOutput, Verbosity};
use framework::view::Engine;

use crate::external_links::model::broken_external_page_track_status::BrokenExternalPageTrackStatus;
use crate::external_links::tasks::check_external_links_task::CheckExternalLinksTask;
use crate::external_links::tasks::link_checker::LinkChecker;

/// The PHP class name of CheckExternalLinksJob.
pub const CLASS: &str = "SilverStripe\\Reports\\ExternalLinks\\Jobs\\CheckExternalLinksJob";

/// QueuedJob::QUEUED
pub const QUEUED: &str = "2";

/// The AbstractQueuedJob state the job sets
#[derive(Default)]
pub struct CheckExternalLinksJob {
    /// `$currentStep`.
    pub current_step: i64,
    /// `$totalSteps`.
    pub total_steps: i64,
    /// `$isComplete`.
    pub is_complete: bool,
}

impl CheckExternalLinksJob {
    /// getTitle()
    pub fn get_title(&self, engine: &Engine) -> String {
        engine.translate(&format!("{CLASS}.TITLE"), "Checking for external broken links")
    }

    /// getJobType()
    pub fn get_job_type(&self) -> &'static str {
        QUEUED
    }

    /// getSignature(): md5(get_class($this))
    pub fn get_signature(&self) -> String {
        use md5::{Digest, Md5};
        Md5::digest(CLASS.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// process(): one page per run
    pub fn process(&mut self, ds: &DataStore, checker: &dyn LinkChecker) -> Result<(), OrmError> {
        let task = CheckExternalLinksTask;
        let track = task.run_links_check(ds, checker, &mut PolyOutput::new(Format::Ansi, Verbosity::Normal, false), Some(1))?;
        self.current_step = BrokenExternalPageTrackStatus::get_completed_pages(ds, &track)?;
        self.total_steps = BrokenExternalPageTrackStatus::get_total_pages(ds, &track)?;
        self.is_complete = track.get_str("Status") == "Completed";
        Ok(())
    }
}
