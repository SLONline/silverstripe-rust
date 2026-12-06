//! `SilverStripe\Dev\FunctionalTest` – a SapphireTest that makes requests through a TestSession
//! (redirections followed) and asserts on the page's HTML by CSS selector.
//!
//! Logging in also puts the member in the main session (PHP's IdentityStore logs in on the
//! dummy controller's request and the current user is a global; a Rust request reads the member from
//! its session).

use std::ops::{Deref, DerefMut};

use dom_crawler::field::SetValue;

use super::css_content_parser::CSSContentParser;
use super::sapphire_test::SapphireTest;
use super::test_session::TestSession;
use crate::control::http_response::HTTPResponse;
use crate::control::session::Session;
use crate::core::config::config::Config;
use crate::security::basic_auth::{BasicAuth, AUTH_PERMISSION};
use crate::security::member_authenticator::session_authentication_handler::SessionAuthenticationHandler;
use crate::security::security_token::SecurityToken;
use crate::security::Member;
use ::config::value::ConfigValue;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\FunctionalTest";

/// `FunctionalTest`: a SapphireTest (reached through `Deref`) with a browser session
pub struct FunctionalTest {
    /// the SapphireTest (the PHP parent class)
    pub test: SapphireTest,
    /// $disable_themes
    pub disable_themes: bool,
    /// $mainSession
    main_session: Option<TestSession>,
    /// $cssParser
    css_parser: Option<CSSContentParser>,
    /// $autoFollowRedirection
    pub auto_follow_redirection: bool,
}

impl Deref for FunctionalTest {
    type Target = SapphireTest;
    fn deref(&self) -> &SapphireTest {
        &self.test
    }
}

impl DerefMut for FunctionalTest {
    fn deref_mut(&mut self) -> &mut SapphireTest {
        &mut self.test
    }
}

impl FunctionalTest {
    /// A functional test around `test`; redirections are followed
    pub fn new(test: SapphireTest) -> FunctionalTest {
        FunctionalTest { test, disable_themes: false, main_session: None, css_parser: None, auto_follow_redirection: true }
    }

    fn main_session(&mut self) -> &mut TestSession {
        self.main_session.get_or_insert_with(TestSession::new)
    }

    /// session(): the session of the main test session
    pub fn session(&mut self) -> &mut Session {
        self.main_session().session()
    }

    /// setUp()
    pub fn set_up(&mut self) {
        self.test.set_up();
        self.main_session = Some(TestSession::new());

        // Disable theme, if necessary
        if Self::get_disable_themes(self) {
            Config::for_class("SilverStripe\\View\\SSViewer").set("theme_enabled", ConfigValue::Bool(false));
        }

        // Flush user
        self.log_out();

        // Unprotect the site, tests are running with the assumption it's off. They will enable it on a case-by-case
        // basis.
        BasicAuth::protect_entire_site(false, AUTH_PERMISSION, None);

        SecurityToken::disable();
    }

    /// tearDown()
    pub fn tear_down(&mut self) {
        SecurityToken::enable();
        self.main_session = None;
        self.test.tear_down();
    }

    /// logInWithPermission($permCode): also in the main session
    pub fn log_in_with_permission(&mut self, perm_code: &[&str]) -> i64 {
        let id = self.test.log_in_with_permission(perm_code);
        self.log_in_session(id);
        id
    }

    /// logInAs($member)
    pub fn log_in_as_member(&mut self, member: Member) {
        let id = member.id();
        self.test.log_in_as_member(member);
        self.log_in_session(id);
    }

    /// logInAs($identifier) with a fixture identifier
    pub fn log_in_as(&mut self, identifier: &str) -> Result<(), String> {
        self.test.log_in_as(identifier)?;
        if let Some(id) = self.test.ds.viewer.as_ref().map(|m| m.id()) {
            self.log_in_session(id);
        }
        Ok(())
    }

    fn log_in_session(&mut self, id: i64) {
        if let Some(member) = Member::load(&self.test.ds, id) {
            SessionAuthenticationHandler::log_in(self.main_session().session(), &member);
        }
    }

    /// logOut()
    pub fn log_out(&mut self) {
        self.test.log_out();
        let var = SessionAuthenticationHandler::get_session_variable();
        self.main_session().session().clear(&var);
    }

    /// withBaseURL($url, $callback)
    pub fn with_base_url(&mut self, url: &str, callback: impl FnOnce(&mut FunctionalTest)) {
        let director = Config::for_class("SilverStripe\\Control\\Director");
        let old_base = director.get("alternate_base_url", ::config::collections::config_collection_interface::Exclude::NONE);
        director.set("alternate_base_url", ConfigValue::Str(url.to_string()));
        callback(self);
        director.set("alternate_base_url", old_base.unwrap_or(ConfigValue::Null));
    }

    /// withBaseFolder($folder, $callback)
    pub fn with_base_folder(&mut self, folder: &str, callback: impl FnOnce(&mut FunctionalTest)) {
        let director = Config::for_class("SilverStripe\\Control\\Director");
        let old_folder = director.get("alternate_base_folder", ::config::collections::config_collection_interface::Exclude::NONE);
        director.set("alternate_base_folder", ConfigValue::Str(folder.to_string()));
        callback(self);
        director.set("alternate_base_folder", old_folder.unwrap_or(ConfigValue::Null));
    }

    /// the response after following a redirection when autoFollowRedirection is on
    fn follow(&mut self) -> Option<&HTTPResponse> {
        let redirected = self.main_session().last_response().is_some_and(|r| r.get_header("Location").is_some_and(|l| !l.is_empty()));
        if self.auto_follow_redirection && redirected {
            return self.main_session().follow_redirection();
        }
        self.main_session().last_response()
    }

    /// get($url, $session, $headers, $cookies)
    pub fn get(&mut self, url: &str, headers: Vec<(String, String)>) -> Option<&HTTPResponse> {
        self.css_parser = None;
        self.main_session().get(url, headers);
        self.follow()
    }

    /// post($url, $data, $headers, $session, $body, $cookies)
    pub fn post(&mut self, url: &str, data: Vec<(String, String)>, headers: Vec<(String, String)>, body: Option<Vec<u8>>) -> Option<&HTTPResponse> {
        self.css_parser = None;
        self.main_session().post(url, data, headers, body);
        self.follow()
    }

    /// submitForm($formID, $button, $data, $withSecurityToken)
    pub fn submit_form(&mut self, form_id: &str, button: Option<&str>, data: Vec<(String, SetValue)>, with_security_token: bool) -> Result<Option<&HTTPResponse>, String> {
        self.css_parser = None;
        self.main_session().submit_form(form_id, button, data, with_security_token)?;
        Ok(self.follow())
    }

    /// content()
    pub fn content(&mut self) -> String {
        self.main_session().last_content()
    }

    /// findAttribute($object, $attribute): the attribute's value, or None (false)
    pub fn find_attribute(&mut self, object: &super::css_content_parser::XmlNode, attribute: &str) -> Option<String> {
        self.css_parser().ok()?.attr(object, attribute)
    }

    /// cssParser()
    pub fn css_parser(&mut self) -> Result<&CSSContentParser, String> {
        if self.css_parser.is_none() {
            let content = self.main_session().last_content();
            self.css_parser = Some(CSSContentParser::new(&content)?);
        }
        Ok(self.css_parser.as_ref().unwrap())
    }

    /// the normalised texts (`trim(preg_replace('/\s+/', ' ', (string)$item))`) of the selector's items
    fn texts(&mut self, selector: &str) -> Result<Vec<String>, String> {
        let parser = self.css_parser()?;
        let ws = regex::Regex::new(r"\s+").unwrap();
        Ok(parser.get_by_selector(selector).unwrap_or_default().iter().map(|i| ws.replace_all(&parser.string(i), " ").trim().to_string()).collect())
    }

    /// the asXML() of the selector's items
    fn xmls(&mut self, selector: &str) -> Result<Vec<String>, String> {
        let parser = self.css_parser()?;
        Ok(parser.get_by_selector(selector).unwrap_or_default().iter().map(|i| parser.as_xml(i)).collect())
    }

    /// assertPartialMatchBySelector($selector, $expectedMatches, $message)
    pub fn assert_partial_match_by_selector(&mut self, selector: &str, expected_matches: &[&str], message: Option<&str>) -> Result<(), String> {
        let mut actuals: Vec<String> = vec![];
        for t in self.texts(selector)? {
            if !actuals.contains(&t) {
                actuals.push(t);
            }
        }
        let message = message.map(str::to_string).unwrap_or_else(|| {
            format!(
                "Failed asserting the CSS selector '{selector}' has a partial match to the expected elements:\n'{}'\n\nInstead the following elements were found:\n'{}'",
                expected_matches.join("'\n'"),
                actuals.join("'\n'")
            )
        });
        for m in expected_matches {
            assert_true(actuals.iter().any(|a| a == m), &message)?;
        }
        Ok(())
    }

    /// assertExactMatchBySelector($selector, $expectedMatches, $message)
    pub fn assert_exact_match_by_selector(&mut self, selector: &str, expected_matches: &[&str], message: Option<&str>) -> Result<(), String> {
        let actuals = self.texts(selector)?;
        let message = message.map(str::to_string).unwrap_or_else(|| {
            format!(
                "Failed asserting the CSS selector '{selector}' has an exact match to the expected elements:\n'{}'\n\nInstead the following elements were found:\n'{}'",
                expected_matches.join("'\n'"),
                actuals.join("'\n'")
            )
        });
        assert_true(expected_matches == actuals.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), &message)
    }

    /// assertPartialHTMLMatchBySelector($selector, $expectedMatches, $message)
    pub fn assert_partial_html_match_by_selector(&mut self, selector: &str, expected_matches: &[&str], message: Option<&str>) -> Result<(), String> {
        let mut actuals: Vec<String> = vec![];
        for x in self.xmls(selector)? {
            if !actuals.contains(&x) {
                actuals.push(x);
            }
        }
        let message = message.map(str::to_string).unwrap_or_else(|| {
            format!(
                "Failed asserting the CSS selector '{selector}' has a partial match to the expected elements:\n'{}'\n\nInstead the following elements were found:\n'{}'",
                expected_matches.join("'\n'"),
                actuals.join("'\n'")
            )
        });
        for m in expected_matches {
            assert_true(actuals.iter().any(|a| a == m), &message)?;
        }
        Ok(())
    }

    /// assertExactHTMLMatchBySelector($selector, $expectedMatches, $message)
    pub fn assert_exact_html_match_by_selector(&mut self, selector: &str, expected_matches: &[&str], message: Option<&str>) -> Result<(), String> {
        let actuals = self.xmls(selector)?;
        let message = message.map(str::to_string).unwrap_or_else(|| {
            format!(
                "Failed asserting the CSS selector '{selector}' has an exact match to the expected elements:\n'{}'\n\nInstead the following elements were found:\n'{}'",
                expected_matches.join("'\n'"),
                actuals.join("'\n'")
            )
        });
        assert_true(expected_matches == actuals.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), &message)
    }

    /// get_disable_themes()
    pub fn get_disable_themes(&self) -> bool {
        self.disable_themes
    }
}

/// assertTrue($condition, $message)
fn assert_true(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(if message.is_empty() { "Failed asserting that false is true.".to_string() } else { format!("{message}\nFailed asserting that false is true.") })
    }
}
