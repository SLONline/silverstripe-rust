//! `donatj\UserAgent\UserAgent` (UserAgentInterface): the parsed parts of a user agent

/// The result of parsing a user agent: platform, browser and browser version (each may be unknown).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserAgent {
    platform: Option<String>,
    browser: Option<String>,
    browser_version: Option<String>,
}

impl UserAgent {
    /// `new UserAgent($platform, $browser, $browserVersion)`.
    pub fn new(platform: Option<String>, browser: Option<String>, browser_version: Option<String>) -> UserAgent {
        UserAgent { platform, browser, browser_version }
    }

    /// `UserAgent::platform()`: the platform (e.g. `Windows`, `Macintosh`), if detected.
    pub fn platform(&self) -> Option<&str> {
        self.platform.as_deref()
    }

    /// `UserAgent::browser()`: the browser (e.g. `Chrome`, `Firefox`), if detected.
    pub fn browser(&self) -> Option<&str> {
        self.browser.as_deref()
    }

    /// `UserAgent::browserVersion()`: the browser version, if detected.
    pub fn browser_version(&self) -> Option<&str> {
        self.browser_version.as_deref()
    }
}
