//! `SilverStripe\Control\Email\TransportFactory` – the mailer transport of `MAILER_DSN`
//! (symfony Transport::fromDsn()).
//!
//! Supported transports: `smtp://host:port` (plain SMTP, no TLS / auth – meant for a local
//! catcher such as tools/mail-sink.py) and `null://null`. The default `sendmail://default`
//! is deliberately not executed: the message is only logged, nothing leaves the machine.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

use super::email::Email;
use crate::core::environment::Environment;

/// The default DSN of the Mailer transport (framework _config/mailer.yml)
pub const DEFAULT_DSN: &str = "sendmail://default";

/// A transport of Transport::fromDsn()
#[derive(Clone, Debug, PartialEq)]
pub enum Transport {
    /// smtp://host:port
    Smtp(String),
    /// null://null
    Null,
    /// any other DSN: not executed
    Unsupported(String),
}

/// Creates the mail `Transport` from a DSN (`MAILER_DSN`).
pub struct TransportFactory;

impl TransportFactory {
    /// create(): `Environment::getEnv('MAILER_DSN') ?: $params['dsn']`
    pub fn create(dsn: Option<&str>) -> Transport {
        let env = Environment::get_env("MAILER_DSN").filter(|v| v.truthy()).map(|v| v.to_php_string());
        let dsn = env.unwrap_or_else(|| dsn.unwrap_or(DEFAULT_DSN).to_string());
        Self::from_dsn(&dsn)
    }

    /// Transport::fromDsn()
    pub fn from_dsn(dsn: &str) -> Transport {
        if let Some(rest) = dsn.strip_prefix("smtp://") {
            let addr = rest.split(['/', '?']).next().unwrap_or("");
            let addr = addr.rsplit_once('@').map(|(_, a)| a).unwrap_or(addr);
            Transport::Smtp(if addr.contains(':') { addr.to_string() } else { format!("{addr}:25") })
        } else if dsn.starts_with("null://") {
            Transport::Null
        } else {
            Transport::Unsupported(dsn.to_string())
        }
    }
}

impl Transport {
    /// TransportInterface::send()
    pub fn send(&self, email: &Email) -> Result<(), String> {
        match self {
            Transport::Smtp(addr) => smtp_send(addr, &email.from, &email.recipients(), &email.to_mime()),
            Transport::Null => Ok(()),
            Transport::Unsupported(dsn) => Err(format!("transport {dsn} is not supported, email to {} not sent", email.to)),
        }
    }
}

fn smtp_send(addr: &str, from: &str, recipients: &[&str], data: &str) -> Result<(), String> {
    let stream = TcpStream::connect(addr).map_err(|e| format!("connect {addr}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut w = stream.try_clone().map_err(|e| e.to_string())?;
    let mut r = BufReader::new(stream);
    let expect = |r: &mut BufReader<TcpStream>, code: &str| -> Result<(), String> {
        loop {
            let mut line = String::new();
            r.read_line(&mut line).map_err(|e| e.to_string())?;
            if !line.starts_with(code) {
                return Err(format!("SMTP: expected {code}, got {}", line.trim_end()));
            }
            if line.as_bytes().get(3) != Some(&b'-') {
                return Ok(());
            }
        }
    };
    let cmd = |w: &mut TcpStream, s: &str| w.write_all(format!("{s}\r\n").as_bytes()).map_err(|e| e.to_string());
    expect(&mut r, "220")?;
    cmd(&mut w, "EHLO [127.0.0.1]")?;
    expect(&mut r, "250")?;
    cmd(&mut w, &format!("MAIL FROM:<{from}>"))?;
    expect(&mut r, "250")?;
    for to in recipients {
        cmd(&mut w, &format!("RCPT TO:<{to}>"))?;
        expect(&mut r, "25")?;
    }
    cmd(&mut w, "DATA")?;
    expect(&mut r, "354")?;
    // dot-stuffing
    let body: String = data
        .split("\r\n")
        .map(|l| if l.starts_with('.') { format!(".{l}") } else { l.to_string() })
        .collect::<Vec<_>>()
        .join("\r\n");
    w.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    // SmtpTransport: the message is followed by "\r\n.\r\n"
    cmd(&mut w, "\r\n.")?;
    expect(&mut r, "250")?;
    cmd(&mut w, "QUIT")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsn() {
        assert_eq!(TransportFactory::from_dsn("smtp://127.0.0.1:1025"), Transport::Smtp("127.0.0.1:1025".into()));
        assert_eq!(TransportFactory::from_dsn("smtp://u:p@mail.test"), Transport::Smtp("mail.test:25".into()));
        assert_eq!(TransportFactory::from_dsn("null://null"), Transport::Null);
    }
}
