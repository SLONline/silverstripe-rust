//! `Embed\Http\UrlPolicy` – which URLs the crawler may fetch: http(s) only, no user info, no
//! private or reserved addresses (unless allowed)

use std::net::ToSocketAddrs;

use super::ip_classifier::IpClassifier;
use super::{HttpError, Request};

/// `Embed\Http\UrlPolicy`.
#[derive(Clone, Debug, Default)]
pub struct UrlPolicy {
    allow_private: bool,
    allowed_hosts: Vec<String>,
    allowed_ports: Option<Vec<u16>>,
}

/// message($reason)
fn message(reason: &str) -> &'static str {
    match reason {
        "scheme" => "The URL scheme is not allowed.",
        "host" => "The URL host is not allowed.",
        "non_public_address" => "The URL resolves to a non-public address.",
        "port" => "The URL port is not allowed.",
        _ => "The redirect target is not allowed.",
    }
}

fn blocked(reason: &str) -> HttpError {
    HttpError::Blocked { message: message(reason).to_string(), reason: reason.to_string() }
}

impl UrlPolicy {
    /// default()
    pub fn default_policy() -> UrlPolicy {
        UrlPolicy::default()
    }

    /// `allowPrivateNetworks()`: a copy that allows private and reserved addresses.
    pub fn allow_private_networks(&self) -> UrlPolicy {
        UrlPolicy { allow_private: true, ..self.clone() }
    }

    /// `withAllowedHosts(...$hosts)`: a copy that lets these hosts (or `*.domain` patterns) resolve to non-public addresses.
    pub fn with_allowed_hosts(&self, hosts: &[&str]) -> UrlPolicy {
        UrlPolicy { allowed_hosts: hosts.iter().map(|h| h.to_string()).collect(), ..self.clone() }
    }

    /// `withAllowedPorts($ports)`: a copy that allows only these ports.
    pub fn with_allowed_ports(&self, ports: &[u16]) -> UrlPolicy {
        UrlPolicy { allowed_ports: Some(ports.to_vec()), ..self.clone() }
    }

    /// validate($request): the addresses of the host, or the reason it is blocked
    pub fn validate(&self, request: &Request) -> Result<Vec<String>, HttpError> {
        let uri = &request.uri;
        let scheme = uri.get_scheme().to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return Err(blocked("scheme"));
        }
        if uri.to_string().contains('\\') || !uri.get_user_info().is_empty() {
            return Err(blocked("host"));
        }
        let host = Self::host(uri.get_host()).ok_or_else(|| blocked("host"))?;
        let port = uri.get_port();
        if port == Some(0) {
            return Err(blocked("port"));
        }
        if let Some(allowed) = &self.allowed_ports {
            let effective = port.unwrap_or(if scheme == "https" { 443 } else { 80 });
            if !allowed.contains(&effective) {
                return Err(blocked("port"));
            }
        }
        let (ips, lookup) = match IpClassifier::canonical(&host) {
            Some(literal) => (vec![literal], host.clone()),
            None => {
                if !host.is_ascii() {
                    // idn_to_ascii() is not available
                    return Err(HttpError::Blocked {
                        message: "Internationalized host names require the intl extension.".into(),
                        reason: "host".into(),
                    });
                }
                (Self::resolve(&host)?, host.clone())
            }
        };
        // One non-public address blocks the whole lookup
        if !self.allow_private && !self.host_allowed(&host) && !self.host_allowed(&lookup) {
            for ip in &ips {
                if !IpClassifier::is_public(ip) && !self.host_allowed(ip) {
                    return Err(blocked("non_public_address"));
                }
            }
        }
        Ok(ips)
    }

    fn host(host: &str) -> Option<String> {
        let host = if host.len() >= 2 && host.starts_with('[') && host.ends_with(']') { &host[1..host.len() - 1] } else { host };
        let host = host.trim_end_matches('.');
        if host.is_empty() || host.bytes().any(|c| c <= 0x20 || c == 0x7f || matches!(c, b'\\' | b'@' | b'[' | b']')) {
            return None;
        }
        Some(host.to_string())
    }

    /// resolve(): gethostbynamel() – the IPv4 addresses of the host
    fn resolve(host: &str) -> Result<Vec<String>, HttpError> {
        let mut ips: Vec<String> = vec![];
        if let Ok(addrs) = (host, 80).to_socket_addrs() {
            for a in addrs.filter(|a| a.is_ipv4()) {
                let ip = a.ip().to_string();
                if !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
        if ips.is_empty() {
            return Err(HttpError::Network(format!("Could not resolve host: {host}")));
        }
        Ok(ips)
    }

    fn host_allowed(&self, host: &str) -> bool {
        let host = host.to_lowercase();
        for pattern in &self.allowed_hosts {
            let pattern = pattern.trim_end_matches('.').to_lowercase();
            if pattern.is_empty() {
                continue;
            }
            if pattern.len() > 2 && pattern.starts_with("*.") {
                let suffix = &pattern[1..];
                if host.len() > suffix.len() && host.ends_with(suffix) {
                    return true;
                }
                continue;
            }
            if host == pattern {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::uri::Uri;

    fn req(u: &str) -> Request {
        Request::new("GET", Uri::parse(u).unwrap())
    }

    #[test]
    fn blocks_private() {
        let p = UrlPolicy::default_policy();
        assert_eq!(p.validate(&req("http://127.0.0.1/")).unwrap_err().to_string(), "The URL resolves to a non-public address.");
        assert_eq!(p.validate(&req("ftp://example.com/")).unwrap_err().to_string(), "The URL scheme is not allowed.");
        assert_eq!(p.validate(&req("http://u@example.com/")).unwrap_err().to_string(), "The URL host is not allowed.");
        assert!(p.allow_private_networks().validate(&req("http://127.0.0.1/")).is_ok());
        assert!(p.with_allowed_hosts(&["*.local"]).validate(&req("http://10.0.0.1/")).is_err());
    }
}
