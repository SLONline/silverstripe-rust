//! SilverStripe\Core\Startup\RequestFlushDiscoverer – `?flush` or `dev/build` of a dev site or the CLI

use super::flush_discoverer::FlushDiscoverer;
use crate::control::http_request::HTTPRequest;
use crate::core::environment::Environment;

/// `RequestFlushDiscoverer`: flushes on `?flush` or `dev/build` of a dev site or the CLI.
pub struct RequestFlushDiscoverer {
    env: Option<String>,
    request: HTTPRequest,
}

impl RequestFlushDiscoverer {
    /// __construct(HTTPRequest $request, $env)
    pub fn new(request: HTTPRequest, env: Option<String>) -> RequestFlushDiscoverer {
        RequestFlushDiscoverer { env, request }
    }

    /// lookupRequest()
    fn lookup_request(&self) -> Option<bool> {
        let get_var = self.request.get_vars().get("flush").is_some();
        let dev_build = self.request.get_url(false) == "dev/build";
        // We specifically return `null` and not `false` here so that
        // it does not override other FlushDiscoverers
        (get_var || dev_build).then_some(true)
    }

    /// isAllowed()
    fn is_allowed(&self) -> Option<bool> {
        (Environment::is_cli() || self.env.as_deref() == Some(crate::core::kernel::DEV)).then_some(true)
    }
}

impl FlushDiscoverer for RequestFlushDiscoverer {
    fn should_flush(&self) -> Option<bool> {
        let allowed = self.is_allowed();
        if allowed != Some(true) {
            return allowed;
        }
        self.lookup_request()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::php_serialize::PhpValue;

    #[test]
    fn flushes_dev_requests() {
        let mut get = PhpValue::arr();
        get.set("flush", PhpValue::str(""));
        let flush = HTTPRequest::new("GET", "about-us", get, PhpValue::arr(), None);
        let build = HTTPRequest::new("GET", "dev/build", PhpValue::arr(), PhpValue::arr(), None);
        let plain = HTTPRequest::new("GET", "about-us", PhpValue::arr(), PhpValue::arr(), None);
        Environment::set_is_cli(Some(false));
        assert_eq!(RequestFlushDiscoverer::new(flush.clone(), Some("dev".into())).should_flush(), Some(true));
        assert_eq!(RequestFlushDiscoverer::new(build, Some("dev".into())).should_flush(), Some(true));
        assert_eq!(RequestFlushDiscoverer::new(plain, Some("dev".into())).should_flush(), None);
        assert_eq!(RequestFlushDiscoverer::new(flush, Some("live".into())).should_flush(), None);
        Environment::set_is_cli(None);
    }
}
