//! `SilverStripe\Dev\TestMailer` – a mailer that keeps the data of the emails it is given instead of sending
//! them; findEmail() searches them by recipient, sender, subject and content (exact, or a `/regex/`).

use crate::control::email::email::Email;
use crate::control::email::mailer_subscriber::MailerSubscriber;
use crate::php_regex::php_regex;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\TestMailer";

/// createData(): the data of a sent email
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SentEmail {
    /// `html` when there is an HTML body, else `plain`
    pub r#type: String,
    /// `To`: the recipients
    pub to: String,
    /// `From`: the sender
    pub from: String,
    /// `Subject`
    pub subject: String,
    /// the HTML body, else the text body
    pub content: String,
    /// the headers of the message (MailerSubscriber's ones)
    pub headers: Vec<(String, String)>,
    /// `PlainContent`: the text body
    pub plain_content: String,
    /// `HtmlContent`: the HTML body
    pub html_content: String,
    /// the attachments: contents, filename, mimetype (Email of the port has none)
    pub attached_files: Vec<(Vec<u8>, String, String)>,
}

impl SentEmail {
    /// `$email[$field]` of the fields findEmail() compares
    pub fn field(&self, field: &str) -> &str {
        match field {
            "To" => &self.to,
            "From" => &self.from,
            "Subject" => &self.subject,
            "Content" => &self.content,
            _ => "",
        }
    }
}

#[derive(Clone, Debug, Default)]
/// `TestMailer`: the emails sent so far
pub struct TestMailer {
    emails_sent: Vec<SentEmail>,
}

thread_local! {
    /// the TestMailer registered as the MailerInterface service (SapphireTest::setUp())
    static REGISTERED: std::cell::RefCell<Option<TestMailer>> = const { std::cell::RefCell::new(None) };
}

impl TestMailer {
    /// A mailer that has sent nothing
    pub fn new() -> TestMailer {
        TestMailer::default()
    }

    /// Injector::inst()->registerService($testMailer, MailerInterface::class); None: the real mailer
    pub fn register(mailer: Option<TestMailer>) {
        REGISTERED.with(|r| *r.borrow_mut() = mailer);
    }

    /// the registered TestMailer (Injector::inst()->get(MailerInterface::class) instanceof TestMailer)
    pub fn with_registered<R>(f: impl FnOnce(Option<&mut TestMailer>) -> R) -> R {
        REGISTERED.with(|r| f(r.borrow_mut().as_mut()))
    }

    /// send(): the MessageEvent (MailerSubscriber::onMessage()), then the data is kept
    pub fn send(&mut self, email: &Email) {
        let mut email = email.clone();
        MailerSubscriber::on_message(&mut email, None);
        self.emails_sent.push(Self::create_data(&email));
    }

    /// createData()
    pub fn create_data(email: &Email) -> SentEmail {
        let html = !email.html.is_empty();
        SentEmail {
            r#type: if html { "html" } else { "plain" }.into(),
            to: email.to.clone(),
            from: email.from.clone(),
            subject: email.subject.clone(),
            content: if html { email.html.clone() } else { email.text.clone() },
            headers: email.extra_headers.clone(),
            plain_content: email.text.clone(),
            html_content: email.html.clone(),
            attached_files: vec![],
        }
    }

    /// the data of the emails sent
    pub fn emails_sent(&self) -> &[SentEmail] {
        &self.emails_sent
    }

    /// findEmail(): the first email whose given (non-empty) fields match; a value starting with `/` is a
    /// regular expression
    pub fn find_email(&self, to: &str, from: Option<&str>, subject: Option<&str>, content: Option<&str>) -> Option<&SentEmail> {
        let compare = [("To", Some(to)), ("From", from), ("Subject", subject), ("Content", content)];
        self.emails_sent.iter().find(|email| {
            compare.iter().all(|(field, value)| {
                let Some(value) = value.filter(|v| !v.is_empty() && *v != "0") else { return true };
                let (mut email_value, mut value) = (email.field(field).to_string(), value.to_string());
                if matches!(*field, "To" | "From") {
                    email_value = normalise_spaces(&email_value);
                    value = normalise_spaces(&value);
                }
                if value.starts_with('/') {
                    php_regex(&value).is_some_and(|r| r.is_match(&email_value))
                } else {
                    value == email_value
                }
            })
        })
    }

    /// clearEmails()
    pub fn clear_emails(&mut self) {
        self.emails_sent.clear();
    }
}

/// normaliseSpaces()
fn normalise_spaces(value: &str) -> String {
    value.replace(", ", ",").replace("; ", ";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_email() {
        let mut m = TestMailer::new();
        m.send(&Email::new("admin@example.com", "a@example.com", "Hello", "<p>Hi there</p>".into()));
        let mut plain = Email::new("x@example.com", "b@example.com", "Plain", String::new());
        plain.text = "just text".into();
        m.send(&plain);
        assert_eq!(m.find_email("a@example.com", None, None, None).map(|e| e.subject.as_str()), Some("Hello"));
        assert_eq!(m.find_email("/@example/", Some("x@example.com"), None, Some("/TEXT/i")).map(|e| e.r#type.as_str()), Some("plain"));
        assert!(m.find_email("a@example.com", None, Some("Plain"), None).is_none());
        assert_eq!(m.find_email("b@example.com", Some(""), None, Some("just text")).map(|e| e.content.as_str()), Some("just text"));
        m.clear_emails();
        assert!(m.emails_sent().is_empty());
    }
}
