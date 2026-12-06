//! `SilverStripe\Control\Email\Email` – a message serialized the way symfony/mime does it
//! (multipart/alternative, quoted-printable parts); send() passes it through the MailerSubscriber
//! and hands it to the transport TransportFactory creates from `MAILER_DSN`.

use super::mailer_subscriber::MailerSubscriber;
use super::transport_factory::TransportFactory;
use crate::control::session::random_hex;

#[derive(Clone, Debug, Default)]
/// `SilverStripe\Control\Email\Email`: an email message.
pub struct Email {
    /// The From address.
    pub from: String,
    /// The To address.
    pub to: String,
    /// Cc addresses.
    pub cc: Vec<String>,
    /// Bcc addresses.
    pub bcc: Vec<String>,
    /// The subject.
    pub subject: String,
    /// The HTML body.
    pub html: String,
    /// The plain-text body.
    pub text: String,
    /// headers MailerSubscriber adds (X-Original-To, …)
    pub extra_headers: Vec<(String, String)>,
}

/// Email.send_all_emails_to
pub const SEND_ALL_EMAILS_TO: &[&str] = &[];
/// Email.cc_all_emails_to
pub const CC_ALL_EMAILS_TO: &[&str] = &[];
/// Email.bcc_all_emails_to
pub const BCC_ALL_EMAILS_TO: &[&str] = &[];
/// Email.send_all_emails_from
pub const SEND_ALL_EMAILS_FROM: &[&str] = &[];

impl Email {
    /// Email::getDefaultFrom() with an empty admin_email: `no-reply@<host>`
    pub fn default_from(host: &str) -> String {
        format!("no-reply@{host}")
    }

    /// Email::updateHtmlAndTextWithRenderedTemplates(): plain part derived from the HTML
    pub fn new(from: &str, to: &str, subject: &str, html: String) -> Email {
        let text = html_plain(&html_entity_decode(&html));
        Email { from: from.into(), to: to.into(), subject: subject.into(), html, text, ..Email::default() }
    }

    /// symfony/mime Message::toString() (after SentMessage added the Message-ID)
    pub fn to_mime(&self) -> String {
        let domain = self.from.split_once('@').map(|(_, d)| d).unwrap_or("");
        let boundary = random_boundary();
        let date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S +0000");
        let mut s = String::new();
        s.push_str(&header_line("From", &self.from));
        s.push_str(&header_line("Subject", &self.subject));
        s.push_str(&header_line("To", &self.to));
        if !self.cc.is_empty() {
            s.push_str(&header_line("Cc", &self.cc.join(", ")));
        }
        for (k, v) in &self.extra_headers {
            s.push_str(&header_line(k, v));
        }
        s.push_str(&format!("Message-ID: <{}@{domain}>\r\n", random_hex(16)));
        s.push_str("MIME-Version: 1.0\r\n");
        s.push_str(&format!("Date: {date}\r\n"));
        s.push_str(&format!("Content-Type: multipart/alternative; boundary={boundary}\r\n\r\n"));
        for (ty, body) in [("plain", &self.text), ("html", &self.html)] {
            s.push_str(&format!("--{boundary}\r\nContent-Type: text/{ty}; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n"));
            s.push_str(&qp_encode(body));
            s.push_str("\r\n");
        }
        s.push_str(&format!("--{boundary}--\r\n"));
        s
    }

    /// Email::send() – errors are logged and swallowed like LostPasswordHandler::sendEmail()
    pub fn send(&self) -> bool {
        // a TestMailer registered as the mailer service keeps the email (NullTransport)
        if crate::dev::test_mailer::TestMailer::with_registered(|m| m.map(|m| m.send(self)).is_some()) {
            return true;
        }
        // Mailer::send(): the MessageEvent with MailerSubscriber::onMessage()
        let mut email = self.clone();
        MailerSubscriber::on_message(&mut email, None);
        if !valid_address(&email.from) || !valid_address(&email.to) {
            eprintln!("Error sending email: invalid address {} -> {}", email.from, email.to);
            return false;
        }
        let res = TransportFactory::create(None).send(&email);
        if let Err(e) = &res {
            eprintln!("Error sending email: {e}");
        }
        res.is_ok()
    }

    /// The envelope recipients (to, cc, bcc)
    pub fn recipients(&self) -> Vec<&str> {
        std::iter::once(self.to.as_str()).chain(self.cc.iter().map(String::as_str)).chain(self.bcc.iter().map(String::as_str)).collect()
    }
}

/// egulias RFC validation, reduced to what matters here: local@domain with a host name or IP
fn valid_address(a: &str) -> bool {
    let Some((local, domain)) = a.rsplit_once('@') else { return false };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.starts_with(['.', '-'])
        && !domain.ends_with(['.', '-'])
        && domain.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn header_line(name: &str, value: &str) -> String {
    format!("{name}: {value}\r\n")
}

/// AbstractMultipartPart::getBoundary(): strtr(base64_encode(random_bytes(6)), '+/', '-_')
fn random_boundary() -> String {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let hex = random_hex(6);
    let bytes: Vec<u8> = (0..12).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0)).collect();
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32;
        for k in (0..4).rev() {
            out.push(B64[((n >> (k * 6)) & 63) as usize] as char);
        }
    }
    out
}

/// QpContentEncoder::encodeString(): PHP quoted_printable_encode() + standardize()
pub fn qp_encode(s: &str) -> String {
    const HEX: &[u8] = b"0123456789ABCDEF";
    const MAXL: usize = 75;
    let b = s.as_bytes();
    let mut out = String::new();
    let mut lp = 0usize;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == b'\r' && next == Some(b'\n') && i + 1 < b.len() {
            out.push_str("\r\n");
            i += 2;
            lp = 0;
            continue;
        }
        if c.is_ascii_control() || c == 0x7f || c & 0x80 != 0 || c == b'=' || (c == b' ' && next == Some(b'\r')) {
            lp += 3;
            let overflow = match c {
                0..=0x7f => lp > MAXL,
                0x80..=0xdf => lp + 3 > MAXL,
                0xe0..=0xef => lp + 6 > MAXL,
                0xf0..=0xf4 => lp + 9 > MAXL,
                _ => false,
            };
            if overflow {
                out.push_str("=\r\n");
                lp = 3;
            }
            out.push('=');
            out.push(HEX[(c >> 4) as usize] as char);
            out.push(HEX[(c & 15) as usize] as char);
        } else {
            lp += 1;
            if lp > MAXL {
                out.push_str("=\r\n");
                lp = 1;
            }
            out.push(c as char);
        }
        i += 1;
    }
    // standardize(): lone CR / LF -> CRLF, encoded CRLF -> real line break
    let out = out.replace("=0D=0A", "\u{1}").replace("=0D", "\u{1}").replace("=0A", "\u{1}");
    let out = out.replace("\t\u{1}", "=09\r\n").replace(" \u{1}", "=20\r\n").replace('\u{1}', "\r\n");
    match out.as_bytes().last() {
        Some(b'\t') => format!("{}=09", &out[..out.len() - 1]),
        Some(b' ') => format!("{}=20", &out[..out.len() - 1]),
        _ => out,
    }
}

/// html_entity_decode() for the entities templates produce
pub fn html_entity_decode(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
}

/// DBHTMLText::Plain()
pub fn html_plain(html: &str) -> String {
    let re_br = regex::Regex::new(r"(?i)<br(\s*)?/?>").unwrap();
    let re_p = regex::Regex::new(r"(?i)</p>").unwrap();
    let text = re_br.replace_all(html, "\n");
    let text = re_p.replace_all(&text, "\n\n");
    let text = strip_tags(&text);
    let re_nl = regex::Regex::new(r"(\r\n|\n|\r){2,}").unwrap();
    let text = re_nl.replace_all(&text, "\n\n");
    html_entity_decode(&text).trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']).to_string()
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qp_like_php() {
        let t = "Hi Test,\n\nHere is your password reset link for http://mail.test.\n\nIf the link above does not work";
        let q = qp_encode(t);
        assert!(q.starts_with("Hi Test,\r\n\r\nHere is your password reset link for http://mail.test.\r\n\r\nI=\r\nf the"), "{q}");
    }

    #[test]
    fn plain() {
        assert_eq!(html_plain("<p>Hi <a href=\"x\">A</a>,</p>\n\n<p>B &amp; c</p>\n"), "Hi A,\n\nB & c");
    }
}
