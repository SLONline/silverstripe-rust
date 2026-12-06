//! `SilverStripe\Control\Middleware\ExecMetricMiddleware` – `?execmetric` in dev: the execution time
//! and peak memory after the response.

use super::http_middleware::{Delegate, HTTPMiddleware};
use crate::control::director::Director;
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;

#[derive(Default)]
/// `SilverStripe\Control\Middleware\ExecMetricMiddleware`.
pub struct ExecMetricMiddleware;

impl ExecMetricMiddleware {
    /// showMetric(): dev mode and `?execmetric`
    fn show_metric(&self, request: &HTTPRequest) -> bool {
        Director::is_dev() && request.get_vars().get("execmetric").is_some()
    }

    /// formatExecutionTime($start, $end): round($diff, 4) seconds
    fn format_execution_time(&self, seconds: f64) -> String {
        format!("{} seconds", crate::php_ops::float_to_string(crate::php_ops::php_round(seconds, 4)))
    }

    /// formatPeakMemoryUsage(): File::format_size(memory_get_peak_usage(true)) – the peak
    /// resident size of the process
    fn format_peak_memory_usage(&self) -> String {
        format_size(peak_rss_bytes())
    }
}

/// File::format_size($size) (silverstripe/assets, which the framework doesn't depend on)
fn format_size(size: u64) -> String {
    let s = size as f64;
    let f = crate::php_ops::float_to_string;
    if size < 1024 {
        return format!("{size} bytes");
    }
    if size < 1024 * 1024 {
        return format!("{} KB", f((s / 1024.0).round()));
    }
    if size < 1024 * 1024 * 10 {
        return format!("{} MB", f((s / (1024.0 * 1024.0) * 10.0).round() / 10.0));
    }
    if size < 1024 * 1024 * 1024 {
        return format!("{} MB", f((s / (1024.0 * 1024.0)).round()));
    }
    format!("{} GB", f((s / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0))
}

/// getrusage(): ru_maxrss (bytes on macOS, kilobytes on Linux)
fn peak_rss_bytes() -> u64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct
    let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
    if rc != 0 {
        return 0;
    }
    let max = unsafe { usage.assume_init() }.ru_maxrss as u64;
    if cfg!(target_os = "macos") { max } else { max * 1024 }
}

impl HTTPMiddleware for ExecMetricMiddleware {
    fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse {
        if !self.show_metric(request) {
            return delegate(request);
        }
        let start = std::time::Instant::now();
        let response = delegate(request);
        // Debug::message($message, false): the message as it is
        print!(
            "Execution time: {}, Peak memory usage: {}\n",
            self.format_execution_time(start.elapsed().as_secs_f64()),
            self.format_peak_memory_usage()
        );
        response
    }
}
