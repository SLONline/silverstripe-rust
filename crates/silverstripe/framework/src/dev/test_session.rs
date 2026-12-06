//! `SilverStripe\Dev\TestSession` – a browser session of a functional test: requests through
//! Director::test() with the session and cookies kept between them, the last response and URL, form
//! submission from the last page (symfony/dom-crawler), and redirection following.
//!
//! The cookies the application sets come back as the response's Set-Cookie headers (PHP's handlers write
//! them into the shared Cookie_Backend object); PHP's pushed Controller has no counterpart here.

use dom_crawler::field::SetValue;
use dom_crawler::Crawler;

use crate::control::director::{Director, MockRequestArgs, MockSession};
use crate::control::http_response::HTTPResponse;
use crate::control::session::Session;
use crate::php_serialize::PhpValue;

use super::css_content_parser::CSSContentParser;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\TestSession";

/// `TestSession`: the session, cookies, last response and last URL of a test browser
pub struct TestSession {
    session: Session,
    cookies: Vec<(String, String)>,
    last_response: Option<HTTPResponse>,
    last_url: Option<String>,
}

impl Default for TestSession {
    fn default() -> Self {
        Self::new()
    }
}

impl TestSession {
    /// __construct(): an empty session and cookie jar
    pub fn new() -> TestSession {
        TestSession { session: Session::with_data(Session::save_path(), PhpValue::arr()), cookies: vec![], last_response: None, last_url: None }
    }

    /// get($url, $session, $headers, $cookies)
    pub fn get(&mut self, url: &str, headers: Vec<(String, String)>) -> &HTTPResponse {
        self.send_request("GET", url, vec![], headers, None)
    }

    /// post($url, $data, $headers, $session, $body, $cookies)
    pub fn post(&mut self, url: &str, data: Vec<(String, String)>, headers: Vec<(String, String)>, body: Option<Vec<u8>>) -> &HTTPResponse {
        self.send_request("POST", url, data, headers, body)
    }

    /// sendRequest($method, $url, $data, $headers, $session, $body, $cookies): the request with a Referer of
    /// the last URL
    pub fn send_request(&mut self, method: &str, url: &str, data: Vec<(String, String)>, mut headers: Vec<(String, String)>, body: Option<Vec<u8>>) -> &HTTPResponse {
        if let Some(last) = &self.last_url {
            if !headers.iter().any(|(k, _)| k == "Referer") {
                headers.push(("Referer".into(), last.clone()));
            }
        }
        let args = MockRequestArgs {
            post_vars: data,
            session: MockSession::Session(&mut self.session),
            http_method: Some(method.to_string()),
            body,
            headers,
            cookies: self.cookies.clone(),
        };
        let (response, _) = Director::test(url, args);
        self.keep_cookies(&response);
        self.last_url = Some(url.to_string());
        self.last_response.insert(response)
    }

    /// the cookies the response sets (or expires) in the jar
    fn keep_cookies(&mut self, response: &HTTPResponse) {
        for (k, v) in response.get_headers() {
            if !k.eq_ignore_ascii_case("set-cookie") {
                continue;
            }
            let pair = v.split(';').next().unwrap_or("");
            let Some((name, value)) = pair.split_once('=') else { continue };
            let name = name.trim().to_string();
            let value = crate::control::rawurldecode(value.trim());
            let expired = value.is_empty() || value == "deleted" || v.to_ascii_lowercase().contains("max-age=0");
            self.cookies.retain(|(n, _)| *n != name);
            if !expired {
                self.cookies.push((name, value));
            }
        }
    }

    /// submitForm($formID, $button, $data, $withSecurityToken): the form of the last page with the data
    /// (and the security token of the page), sent to its action
    pub fn submit_form(&mut self, form_id: &str, button: Option<&str>, data: Vec<(String, SetValue)>, with_security_token: bool) -> Result<&HTTPResponse, String> {
        let Some(page) = self.last_page() else {
            return Err("TestSession::submitForm called when there is no form loaded. Visit the page with the form first".into());
        };
        let form_crawler = page.filter_xpath(&format!("//form[@id='{form_id}']"));
        let mut form = form_crawler.form(None, None).map_err(|_| format!("TestSession::submitForm failed to find the form '{form_id}'"))?;
        for (field_name, value) in data {
            if form.has(&field_name) {
                form.get_field_mut(&field_name)?.set_value(value)?;
            }
        }
        if with_security_token && form.has("SecurityID") {
            let security_field = page.filter_xpath(&format!("//input[@id='{form_id}_SecurityID']"));
            let token = security_field.attr("value", None).ok().flatten();
            form.get_field_mut("SecurityID")?.set_value(token.map(SetValue::Str).unwrap_or(SetValue::Null))?;
        }
        let mut values = form.get_php_values();
        if let Some(button) = button {
            let btn_xpath = format!("//button[@name='{button}'] | //input[@name='{button}'][@type='button' or @type='submit']");
            if form_crawler.children(None)?.filter_xpath(&btn_xpath).count() == 0 {
                return Err(format!("Can't find button '{button}' to submit as part of test."));
            }
            match values.iter_mut().find(|(k, _)| k == button) {
                Some(v) => v.1 = "1".into(),
                None => values.push((button.to_string(), "1".into())),
            }
        }
        let method = form.get_method();
        let uri = Director::make_relative(&form.get_uri()?);
        drop(form);
        Ok(self.send_request(&method, &uri, values, vec![], None))
    }

    /// followRedirection(): a GET of the Location of the last response (without its fragment)
    pub fn follow_redirection(&mut self) -> Option<&HTTPResponse> {
        let location = self.last_response.as_ref()?.get_header("Location")?.to_string();
        if location.is_empty() {
            return None;
        }
        let url = Director::make_relative(&location);
        let url = url.split('#').find(|p| !p.is_empty()).unwrap_or("").to_string();
        Some(self.get(&url, vec![]))
    }

    /// wasRedirected()
    pub fn was_redirected(&self) -> bool {
        self.last_response.as_ref().is_some_and(|r| (300..400).contains(&r.get_status_code()))
    }

    /// lastResponse()
    pub fn last_response(&self) -> Option<&HTTPResponse> {
        self.last_response.as_ref()
    }

    /// lastUrl()
    pub fn last_url(&self) -> Option<&str> {
        self.last_url.as_deref()
    }

    /// lastContent()
    pub fn last_content(&self) -> String {
        self.last_response.as_ref().and_then(|r| r.get_body()).unwrap_or("").to_string()
    }

    /// cssParser()
    pub fn css_parser(&self) -> Result<CSSContentParser, String> {
        CSSContentParser::new(&self.last_content())
    }

    /// lastPage(): the Crawler of the last content with its absolute URL
    pub fn last_page(&self) -> Option<Crawler> {
        let last_url = self.last_url.as_deref()?;
        let uri = Director::absolute_url(last_url, Director::BASE);
        Crawler::new(Some(&self.last_content()), uri.as_deref(), None).ok()
    }

    /// session()
    pub fn session(&mut self) -> &mut Session {
        &mut self.session
    }

    /// the cookies of the session's jar
    pub fn cookies(&self) -> &[(String, String)] {
        &self.cookies
    }
}
