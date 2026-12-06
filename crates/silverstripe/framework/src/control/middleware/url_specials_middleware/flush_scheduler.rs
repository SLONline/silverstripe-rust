//! SilverStripe\Control\Middleware\URLSpecialsMiddleware\FlushScheduler – schedules a flush for the next
//! request when this one asks for it (`?flush` or `dev/build`)

use crate::control::middleware::request_url;
use crate::control::request::HttpRequest;

/// `URLSpecialsMiddleware\FlushScheduler` (PHP trait): schedules a flush for the next request.
pub trait FlushScheduler {
    /// scheduleFlush($request): `kernel_is_flushed` is Kernel::isFlushed(), `schedule` is
    /// ScheduledFlushDiscoverer::scheduleFlush($kernel)
    fn schedule_flush(&self, request: &HttpRequest, kernel_is_flushed: Option<bool>, schedule: &dyn Fn() -> bool) -> bool {
        if request.get_vars_array().get("flush").is_some() || request_url(request) == "dev/build" {
            if kernel_is_flushed != Some(true) {
                schedule();
                return true;
            }
        }
        false
    }
}
