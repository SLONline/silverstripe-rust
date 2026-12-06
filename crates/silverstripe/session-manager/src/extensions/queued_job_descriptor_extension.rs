//! `SilverStripe\SessionManager\Extensions\QueuedJobDescriptorExtension`: onAfterBuild() queues the
//! GarbageCollectionJob. Applied only when symbiote/silverstripe-queuedjobs is installed (it is not in the
//! reference project), so nothing registers it.

use crate::jobs::garbage_collection_job::GarbageCollectionJob;

/// `QueuedJobDescriptorExtension` (Extension of QueuedJobDescriptor).
pub struct QueuedJobDescriptorExtension;

impl QueuedJobDescriptorExtension {
    /// onAfterBuild()
    pub fn on_after_build(&self) {
        GarbageCollectionJob.require_default_job();
    }
}
