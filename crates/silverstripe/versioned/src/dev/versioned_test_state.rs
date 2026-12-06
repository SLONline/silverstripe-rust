//! `SilverStripe\Versioned\Dev\VersionedTestState`: a test keeps the reading mode it found (setUp() /
//! tearDown()); a test class starts and ends in the draft stage (setUpOnce() / tearDownOnce()). The reading
//! mode lives in the `DataStore` here, the draft site is always secured.

use framework::orm::versioned_archive::ArchiveMode;
use framework::orm::{DataStore, Stage};

/// `VersionedTestState`.
#[derive(Default)]
pub struct VersionedTestState {
    /// the reading mode before the test: stage and archive mode
    readingmode: Option<(Stage, Option<ArchiveMode>)>,
}

impl VersionedTestState {
    /// setUp(): remember the reading mode
    pub fn set_up(&mut self, ds: &DataStore) {
        self.readingmode = Some((ds.get_stage(), ds.archive_mode()));
    }

    /// tearDown(): restore the reading mode
    pub fn tear_down(&mut self, ds: &DataStore) {
        if let Some((stage, archive)) = self.readingmode.take() {
            ds.set_stage(stage);
            ds.set_archive_mode(archive);
        }
    }

    /// setUpOnce()
    pub fn set_up_once(&mut self, ds: &DataStore) {
        Self::reset_state(ds);
    }

    /// tearDownOnce()
    pub fn tear_down_once(&mut self, ds: &DataStore) {
        Self::reset_state(ds);
    }

    /// resetState(): no reading mode, the draft stage
    fn reset_state(ds: &DataStore) {
        ds.set_archive_mode(None);
        ds.set_stage(Stage::Draft);
    }
}
