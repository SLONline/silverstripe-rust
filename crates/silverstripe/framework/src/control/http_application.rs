//! SilverStripe\Control\HTTPApplication – runs a request through the middlewares, booting the kernel
//! (with a flush when a FlushDiscoverer asks for one) before the handler

use super::director::Director;
use super::http_request::HTTPRequest;
use super::http_response::HTTPResponse;
use super::http_response_exception::HTTPResponseException;
use super::middleware::http_middleware_aware::HTTPMiddlewareAware;
use crate::core::environment::Environment;
use crate::core::kernel::Kernel;
use crate::core::startup::composite_flush_discoverer::CompositeFlushDiscoverer;
use crate::core::startup::deploy_flush_discoverer::DeployFlushDiscoverer;
use crate::core::startup::flush_discoverer::FlushDiscoverer;
use crate::core::startup::request_flush_discoverer::RequestFlushDiscoverer;
use crate::core::startup::scheduled_flush_discoverer::ScheduledFlushDiscoverer;

/// `SilverStripe\Control\HTTPApplication`: runs a request through the middlewares after booting the kernel.
pub struct HTTPApplication {
    /// HTTPMiddlewareAware
    pub middleware: HTTPMiddlewareAware,
    kernel: Box<dyn Kernel>,
    flush_discoverer: Option<Box<dyn FlushDiscoverer>>,
}

impl HTTPApplication {
    /// __construct(Kernel $kernel)
    pub fn new(kernel: Box<dyn Kernel>) -> HTTPApplication {
        HTTPApplication { middleware: HTTPMiddlewareAware::default(), kernel, flush_discoverer: None }
    }

    /// setFlushDiscoverer(FlushDiscoverer $discoverer)
    pub fn set_flush_discoverer(&mut self, discoverer: Box<dyn FlushDiscoverer>) -> &mut Self {
        self.flush_discoverer = Some(discoverer);
        self
    }

    /// shouldFlush() of getFlushDiscoverer($request): the set one, else the scheduled flush, a deploy and
    /// the request's `?flush`
    pub fn should_flush(&self, request: &HTTPRequest) -> Option<bool> {
        if let Some(d) = &self.flush_discoverer {
            return d.should_flush();
        }
        CompositeFlushDiscoverer::new(vec![
            Box::new(ScheduledFlushDiscoverer::new()),
            Box::new(DeployFlushDiscoverer::new(None)),
            Box::new(RequestFlushDiscoverer::new(request.clone(), self.get_environment_type())),
        ])
        .should_flush()
    }

    /// getEnvironmentType(): the kernel's environment, else SS_ENVIRONMENT_TYPE
    fn get_environment_type(&self) -> Option<String> {
        let kernel_env = self.kernel.get_environment();
        if !kernel_env.is_empty() {
            return Some(kernel_env);
        }
        Environment::get_env("SS_ENVIRONMENT_TYPE").map(|v| v.to_php_string())
    }

    /// getKernel()
    pub fn get_kernel(&mut self) -> &mut dyn Kernel {
        self.kernel.as_mut()
    }

    /// handle(HTTPRequest $request): Director::singleton()->handleRequest() after the kernel's boot
    pub fn handle(&mut self, request: &mut HTTPRequest) -> HTTPResponse {
        let flush = self.should_flush(request).unwrap_or(false);
        self.execute(request, &mut |request| Ok(Director::default().handle_request(request)), flush)
    }

    /// execute($request, $callback, $flush): the middlewares around the boot and `$callback`; a thrown
    /// HTTPResponse_Exception is its response; the kernel shuts down at the end
    pub fn execute(
        &mut self,
        request: &mut HTTPRequest,
        callback: &mut dyn FnMut(&mut HTTPRequest) -> Result<HTTPResponse, HTTPResponseException>,
        flush: bool,
    ) -> HTTPResponse {
        let HTTPApplication { middleware, kernel, .. } = self;
        let response = middleware.call_middleware(request, &mut |request: &mut HTTPRequest| {
            // Pre-request boot
            if let Err(e) = kernel.boot(flush) {
                let mut r = HTTPResponse::create(&e);
                let _ = r.set_status_code(500, None);
                return r;
            }
            match callback(request) {
                Ok(r) => r,
                Err(e) => e.into_response(),
            }
        });
        self.kernel.shutdown();
        response
    }
}

impl crate::core::application::Application for HTTPApplication {
    fn get_kernel(&mut self) -> &mut dyn Kernel {
        HTTPApplication::get_kernel(self)
    }

    fn execute(
        &mut self,
        request: &mut HTTPRequest,
        callback: &mut dyn FnMut(&mut HTTPRequest) -> Result<HTTPResponse, HTTPResponseException>,
        flush: bool,
    ) -> HTTPResponse {
        HTTPApplication::execute(self, request, callback, flush)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::startup::callback_flush_discoverer::CallbackFlushDiscoverer;
    use crate::php_serialize::PhpValue;

    struct TestKernel {
        booted: Option<bool>,
        shut_down: bool,
    }

    impl Kernel for TestKernel {
        fn boot(&mut self, flush: bool) -> Result<(), String> {
            self.booted = Some(flush);
            Ok(())
        }
        fn is_flushed(&self) -> Option<bool> {
            self.booted
        }
        fn get_environment(&self) -> String {
            "dev".into()
        }
        fn set_environment(&mut self, _environment: &str) -> Result<(), String> {
            Ok(())
        }
        fn shutdown(&mut self) {
            self.shut_down = true;
        }
    }

    #[test]
    fn boots_and_flushes() {
        let mut app = HTTPApplication::new(Box::new(TestKernel { booted: None, shut_down: false }));
        let mut get = PhpValue::arr();
        get.set("flush", PhpValue::str("1"));
        let mut request = HTTPRequest::new("GET", "x", get, PhpValue::arr(), None);
        crate::core::environment::Environment::set_is_cli(Some(false));
        assert_eq!(app.should_flush(&request), Some(true));
        let r = app.execute(&mut request, &mut |_| Ok(HTTPResponse::create("ok")), true);
        assert_eq!(r.get_body(), Some("ok"));
        assert_eq!(app.get_kernel().is_flushed(), Some(true));
        app.set_flush_discoverer(Box::new(CallbackFlushDiscoverer::new(|| Some(false))));
        assert_eq!(app.should_flush(&request), Some(false));
        crate::core::environment::Environment::set_is_cli(None);
    }
}
