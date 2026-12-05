//! `SilverStripe\Control\HasRequestHandler` – an object (a Form, a GridField) that hands its
//! requests to a RequestHandler.

pub trait HasRequestHandler {
    type Handler;

    /// getRequestHandler()
    fn get_request_handler(&self) -> Self::Handler;
}
