//! `SilverStripe\Core\Kernel` – the application kernel: boots the manifests, config and injector

/// Kernel::TEST
pub const TEST: &str = "test";
/// Kernel::DEV
pub const DEV: &str = "dev";
/// Kernel::LIVE
pub const LIVE: &str = "live";

/// `SilverStripe\Core\Kernel`: boots the application and knows its environment type.
pub trait Kernel {
    /// boot($flush = false)
    fn boot(&mut self, flush: bool) -> Result<(), String>;
    /// isFlushed()
    fn is_flushed(&self) -> Option<bool>;
    /// getEnvironment()
    fn get_environment(&self) -> String;
    /// setEnvironment($environment)
    fn set_environment(&mut self, environment: &str) -> Result<(), String>;
    /// shutdown()
    fn shutdown(&mut self) {}
}
