//! `SilverStripe\Dev\TestOnly` – a marker interface: classes that implement it exist only for tests
//! (ClassManifest leaves them out of the class list unless tests are running)

/// The PHP interface name
pub const CLASS: &str = "SilverStripe\\Dev\\TestOnly";

/// interface TestOnly {}
pub trait TestOnly {}
