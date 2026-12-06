//! `SilverStripe\Control\HasRequestHandler` – an object (a Form, a GridField) that hands its
//! requests to a RequestHandler.

/// `SilverStripe\Control\HasRequestHandler`: an object that hands its requests to a request handler.
pub trait HasRequestHandler {
    /// The request handler type.
    type Handler;

    /// getRequestHandler()
    fn get_request_handler(&self) -> Self::Handler;
}
