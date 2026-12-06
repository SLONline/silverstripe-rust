//! `SilverStripe\Control\NullHTTPRequest` – the empty request of a controller without one.

use super::http_request::HTTPRequest;
use crate::php_serialize::PhpValue;

/// `SilverStripe\Control\NullHTTPRequest`: an empty request.
pub struct NullHTTPRequest;

impl NullHTTPRequest {
    /// __construct(): parent::__construct(null, null)
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> HTTPRequest {
        HTTPRequest::new("", "", PhpValue::arr(), PhpValue::arr(), None)
    }
}
