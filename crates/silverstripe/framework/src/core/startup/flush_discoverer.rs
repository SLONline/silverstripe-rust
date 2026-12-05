//! SilverStripe\Core\Startup\FlushDiscoverer

/// `FlushDiscoverer`: shouldFlush() is true, false, or null (no opinion)
pub trait FlushDiscoverer {
    /// shouldFlush()
    fn should_flush(&self) -> Option<bool>;
}
