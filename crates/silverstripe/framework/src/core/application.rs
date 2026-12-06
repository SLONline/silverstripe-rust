//! `SilverStripe\Core\Application` (interface) – an application that runs requests on a kernel

use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;
use crate::control::http_response_exception::HTTPResponseException;
use crate::core::kernel::Kernel;

/// `SilverStripe\Core\Application`: runs a request through the control chain on its kernel.
pub trait Application {
    /// getKernel(): the kernel for this application
    fn get_kernel(&mut self) -> &mut dyn Kernel;

    /// execute(HTTPRequest $request, callable $callback, $flush = false): invoke the application
    /// control chain
    fn execute(
        &mut self,
        request: &mut HTTPRequest,
        callback: &mut dyn FnMut(&mut HTTPRequest) -> Result<HTTPResponse, HTTPResponseException>,
        flush: bool,
    ) -> HTTPResponse;
}
