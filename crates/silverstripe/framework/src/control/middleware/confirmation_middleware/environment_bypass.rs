//! SilverStripe\Control\Middleware\ConfirmationMiddleware\EnvironmentBypass – no confirmation in the
//! listed environment types

use super::Bypass;
use crate::control::request::HttpRequest;

/// `ConfirmationMiddleware\EnvironmentBypass`: bypasses confirmation in the listed environment types.
pub struct EnvironmentBypass {
    environments: Vec<String>,
}

impl EnvironmentBypass {
    /// `__construct(...$environments)`.
    pub fn new(environments: &[&str]) -> Self {
        EnvironmentBypass { environments: environments.iter().map(|e| e.to_string()).collect() }
    }
}

impl Bypass for EnvironmentBypass {
    /// in_array(Director::get_environment_type(), $this->environments, true)
    fn check_request_for_bypass(&self, _request: &HttpRequest, env_type: &str) -> bool {
        self.environments.iter().any(|e| e == env_type)
    }
}
