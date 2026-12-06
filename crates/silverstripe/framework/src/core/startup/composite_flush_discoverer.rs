//! SilverStripe\Core\Startup\CompositeFlushDiscoverer – the first discoverer with an opinion decides

use super::flush_discoverer::FlushDiscoverer;

/// `CompositeFlushDiscoverer`: asks its discoverers in order; the first with an opinion decides.
#[derive(Default)]
pub struct CompositeFlushDiscoverer {
    discoverers: Vec<Box<dyn FlushDiscoverer>>,
}

impl CompositeFlushDiscoverer {
    /// __construct(array $discoverers) (ArrayIterator)
    pub fn new(discoverers: Vec<Box<dyn FlushDiscoverer>>) -> CompositeFlushDiscoverer {
        CompositeFlushDiscoverer { discoverers }
    }
}

impl FlushDiscoverer for CompositeFlushDiscoverer {
    fn should_flush(&self) -> Option<bool> {
        self.discoverers.iter().find_map(|d| d.should_flush())
    }
}
