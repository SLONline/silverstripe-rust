//! `SilverStripe\Control\Email\MailerSubscriber` – the MessageEvent subscriber of the Mailer: applies
//! Email.send_all_emails_to / cc_all_emails_to / bcc_all_emails_to / send_all_emails_from and makes
//! the URLs of the bodies absolute.

use super::email::{Email, BCC_ALL_EMAILS_TO, CC_ALL_EMAILS_TO, SEND_ALL_EMAILS_FROM, SEND_ALL_EMAILS_TO};
use crate::control::http;
use crate::control::RequestContext;

/// `SilverStripe\Control\Email\MailerSubscriber` (static API).
pub struct MailerSubscriber;

impl MailerSubscriber {
    /// onMessage(): `req` is the current request (Director::absoluteBaseURL() of HTTP::absoluteURLs())
    pub fn on_message(email: &mut Email, req: Option<&RequestContext>) {
        Self::apply_config(email);
        if let Some(req) = req {
            Self::update_urls(email, req);
        }
    }

    /// applyConfig()
    fn apply_config(email: &mut Email) {
        if !SEND_ALL_EMAILS_TO.is_empty() {
            Self::set_to(email, SEND_ALL_EMAILS_TO);
        }
        email.cc.extend(CC_ALL_EMAILS_TO.iter().map(|s| s.to_string()));
        email.bcc.extend(BCC_ALL_EMAILS_TO.iter().map(|s| s.to_string()));
        if !SEND_ALL_EMAILS_FROM.is_empty() {
            Self::set_from(email, SEND_ALL_EMAILS_FROM);
        }
    }

    /// setTo(): the old recipients as X-Original-* headers, then only the configured recipients
    fn set_to(email: &mut Email, send_all_to: &[&str]) {
        if !email.to.is_empty() {
            email.extra_headers.push(("X-Original-To".into(), email.to.clone()));
        }
        if !email.cc.is_empty() {
            email.extra_headers.push(("X-Original-Cc".into(), email.cc.join(", ")));
        }
        if !email.bcc.is_empty() {
            email.extra_headers.push(("X-Original-Bcc".into(), email.bcc.join(", ")));
        }
        email.to = send_all_to.join(", ");
        email.cc.clear();
        email.bcc.clear();
    }

    /// setFrom()
    fn set_from(email: &mut Email, send_all_from: &[&str]) {
        if !email.from.is_empty() {
            email.extra_headers.push(("X-Original-From".into(), email.from.clone()));
        }
        email.from = send_all_from.join(", ");
    }

    /// updateUrls(): HTTP::absoluteURLs() of the HTML and text bodies
    fn update_urls(email: &mut Email, req: &RequestContext) {
        if !email.html.is_empty() {
            email.html = http::absolute_urls(&email.html, req);
        }
        if !email.text.is_empty() {
            email.text = http::absolute_urls(&email.text, req);
        }
    }
}
