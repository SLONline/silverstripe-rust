//! SilverStripe\Control\Email

#[allow(clippy::module_inception)]
pub mod email;
pub mod mailer_subscriber;
pub mod transport_factory;

pub use email::*;
