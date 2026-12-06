//! SilverStripe\Core\Startup\CallbackFlushDiscoverer – a callback decides

use super::flush_discoverer::FlushDiscoverer;

/// `CallbackFlushDiscoverer`: a flush discoverer whose callback decides.
pub struct CallbackFlushDiscoverer {
    callback: Box<dyn Fn() -> Option<bool>>,
}

impl CallbackFlushDiscoverer {
    /// __construct(callable $callback)
    pub fn new(callback: impl Fn() -> Option<bool> + 'static) -> CallbackFlushDiscoverer {
        CallbackFlushDiscoverer { callback: Box::new(callback) }
    }
}

impl FlushDiscoverer for CallbackFlushDiscoverer {
    fn should_flush(&self) -> Option<bool> {
        (self.callback)()
    }
}
