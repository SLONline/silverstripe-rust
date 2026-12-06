//! SilverStripe\Core\Startup\ScheduledFlushDiscoverer – a flush scheduled by an earlier request
//! (`?flush` confirmed by URLSpecialsMiddleware). The class manifest's `isFlushScheduled()` flag is
//! the process-wide state here; the flushed boot of the next request clears it.

use std::sync::atomic::{AtomicBool, Ordering};

use super::flush_discoverer::FlushDiscoverer;

/// ClassManifest::isFlushScheduled()
static FLUSH_SCHEDULED: AtomicBool = AtomicBool::new(false);

/// `ScheduledFlushDiscoverer`: flushes when an earlier request scheduled a flush.
#[derive(Default)]
pub struct ScheduledFlushDiscoverer;

impl ScheduledFlushDiscoverer {
    /// __construct(Kernel $kernel)
    pub fn new() -> ScheduledFlushDiscoverer {
        ScheduledFlushDiscoverer
    }

    /// getFlush()
    fn get_flush(&self) -> bool {
        FLUSH_SCHEDULED.load(Ordering::SeqCst)
    }

    /// scheduleFlush(Kernel $kernel): true when the flush was not scheduled yet
    pub fn schedule_flush() -> bool {
        !FLUSH_SCHEDULED.swap(true, Ordering::SeqCst)
    }

    /// Kernel::boot($flush = true): the manifest is regenerated, which clears the schedule. Returns
    /// whether a flush was scheduled.
    pub fn take_scheduled() -> bool {
        FLUSH_SCHEDULED.swap(false, Ordering::SeqCst)
    }
}

impl FlushDiscoverer for ScheduledFlushDiscoverer {
    fn should_flush(&self) -> Option<bool> {
        if self.get_flush() {
            return Some(true);
        }
        None
    }
}
