//! `donatj\UserAgent\UserAgent` (UserAgentInterface): the parsed parts of a user agent

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserAgent {
    platform: Option<String>,
    browser: Option<String>,
    browser_version: Option<String>,
}

impl UserAgent {
    pub fn new(platform: Option<String>, browser: Option<String>, browser_version: Option<String>) -> UserAgent {
        UserAgent { platform, browser, browser_version }
    }

    pub fn platform(&self) -> Option<&str> {
        self.platform.as_deref()
    }

    pub fn browser(&self) -> Option<&str> {
        self.browser.as_deref()
    }

    pub fn browser_version(&self) -> Option<&str> {
        self.browser_version.as_deref()
    }
}
