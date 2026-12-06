//! SilverStripe\Control\Middleware\TrustedProxyMiddleware – for a request from a trusted proxy
//! (SS_TRUSTED_PROXY_IPS) the host, the scheme and the client IP come from the forwarding headers

use std::net::IpAddr;
use std::sync::OnceLock;

use crate::control::request::HttpRequest;

static TRUSTED_PROXY_IPS: OnceLock<Option<String>> = OnceLock::new();

/// `SilverStripe\Control\Middleware\TrustedProxyMiddleware` (the trusted proxy IPs are process-wide).
pub struct TrustedProxyMiddleware;

const PROXY_HOST_HEADERS: &[&str] = &["X-Forwarded-Host"];
const PROXY_IP_HEADERS: &[&str] = &["Client-IP", "X-Forwarded-For"];
const PROXY_SCHEME_HEADERS: &[&str] = &["X-Forwarded-Protocol", "X-Forwarded-Proto"];

impl TrustedProxyMiddleware {
    /// Injector property TrustedProxyIPs: '`SS_TRUSTED_PROXY_IPS`'
    pub fn set_trusted_proxy_ips(ips: Option<String>) {
        let _ = TRUSTED_PROXY_IPS.set(ips);
    }

    /// `getTrustedProxyIPs()`: the value set by `set_trusted_proxy_ips()`.
    pub fn get_trusted_proxy_ips() -> Option<&'static str> {
        TRUSTED_PROXY_IPS.get().and_then(|o| o.as_deref())
    }

    /// process(): rewrites the request in place; returns the forwarded scheme (HTTPRequest::setScheme())
    pub fn process(req: &mut HttpRequest) -> Option<String> {
        if !Self::is_trusted_proxy(req) {
            return None;
        }
        for h in PROXY_HOST_HEADERS {
            if let Some(list) = req.header(h).filter(|v| !v.is_empty()) {
                // strtok($hostList, ','): the first non-empty token
                let host = list.split(',').find(|s| !s.is_empty()).unwrap_or("").to_string();
                set_header(req, "Host", &host);
                req.host = host;
                break;
            }
        }
        let mut scheme = None;
        for h in PROXY_SCHEME_HEADERS {
            if let Some(v) = req.header(h).filter(|v| !v.is_empty()) {
                scheme = Some(v.to_lowercase());
                break;
            }
        }
        for h in PROXY_IP_HEADERS {
            if let Some(v) = req.header(h).filter(|v| !v.is_empty()) {
                if let Some(ip) = Self::get_ip_from_header_value(v) {
                    req.ip = ip;
                    break;
                }
            }
        }
        scheme
    }

    /// `isTrustedProxy()`: the request's remote IP is one of the trusted proxy IPs (`*` trusts all, empty or `none` none).
    pub fn is_trusted_proxy(req: &HttpRequest) -> bool {
        let trusted = match Self::get_trusted_proxy_ips() {
            None | Some("") | Some("none") => return false,
            Some(t) => t,
        };
        if trusted == "*" {
            return true;
        }
        if req.ip.is_empty() {
            return false;
        }
        let list: Vec<&str> = split_list(trusted);
        check_ip(&req.ip, &list)
    }

    /// getIPFromHeaderValue(): public IPs first, then non-private ones, then any valid one
    pub fn get_ip_from_header_value(value: &str) -> Option<String> {
        let ips = split_list(value);
        let filters: [fn(&IpAddr) -> bool; 3] = [
            |ip| !is_private(ip) && !is_reserved(ip),
            |ip| !is_private(ip),
            |_| true,
        ];
        for f in filters {
            for ip in &ips {
                if let Ok(addr) = ip.parse::<IpAddr>() {
                    if f(&addr) {
                        return Some(ip.to_string());
                    }
                }
            }
        }
        None
    }
}

/// preg_split('/\s*,\s*/', $value)
fn split_list(s: &str) -> Vec<&str> {
    let mut out: Vec<&str> = s.split(',').map(|p| p.trim_matches(|c: char| c.is_ascii_whitespace())).collect();
    // leading/trailing whitespace of the whole string is kept by preg_split
    if let (Some(first), Some(orig)) = (out.first_mut(), s.split(',').next()) {
        *first = orig.trim_end_matches(|c: char| c.is_ascii_whitespace());
    }
    if out.len() > 1 {
        let last_orig = s.rsplit(',').next().unwrap_or("");
        let n = out.len() - 1;
        out[n] = last_orig.trim_start_matches(|c: char| c.is_ascii_whitespace());
    }
    out
}

fn set_header(req: &mut HttpRequest, name: &str, value: &str) {
    req.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
    req.headers.push((name.to_lowercase(), value.to_string()));
}

/// Symfony IpUtils::checkIp(): an address or a CIDR subnet
pub fn check_ip(ip: &str, list: &[&str]) -> bool {
    let Ok(addr) = ip.parse::<IpAddr>() else { return false };
    list.iter().any(|entry| {
        let (net, bits) = match entry.split_once('/') {
            Some((n, b)) => match b.parse::<u32>() {
                Ok(b) => (n, Some(b)),
                Err(_) => return false,
            },
            None => (*entry, None),
        };
        let Ok(net) = net.parse::<IpAddr>() else { return false };
        match (addr, net) {
            (IpAddr::V4(a), IpAddr::V4(n)) => {
                let bits = bits.unwrap_or(32);
                if bits > 32 {
                    return false;
                }
                if bits == 0 {
                    return true;
                }
                let mask = u32::MAX << (32 - bits);
                (u32::from(a) & mask) == (u32::from(n) & mask)
            }
            (IpAddr::V6(a), IpAddr::V6(n)) => {
                let bits = bits.unwrap_or(128);
                if bits == 0 || bits > 128 {
                    return false;
                }
                let mask = u128::MAX << (128 - bits);
                (u128::from(a) & mask) == (u128::from(n) & mask)
            }
            _ => false,
        }
    })
}

/// FILTER_FLAG_NO_PRIV_RANGE
fn is_private(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private(),
        IpAddr::V6(v) => (v.segments()[0] & 0xfe00) == 0xfc00,
    }
}

/// FILTER_FLAG_NO_RES_RANGE
fn is_reserved(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            o[0] == 0 || o[0] == 127 || (o[0] == 169 && o[1] == 254) || o[0] >= 240
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            v.is_loopback() || v.is_unspecified() || (s[0] & 0xffc0) == 0xfe80 || (s[0] == 0x2001 && s[1] == 0x0db8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_from_header() {
        assert_eq!(TrustedProxyMiddleware::get_ip_from_header_value("10.0.0.1, 8.8.8.8").as_deref(), Some("8.8.8.8"));
        assert_eq!(TrustedProxyMiddleware::get_ip_from_header_value("127.0.0.1, 10.0.0.1").as_deref(), Some("127.0.0.1"));
        assert_eq!(TrustedProxyMiddleware::get_ip_from_header_value("10.0.0.1,x").as_deref(), Some("10.0.0.1"));
        assert_eq!(TrustedProxyMiddleware::get_ip_from_header_value("nope"), None);
        assert!(check_ip("192.168.1.5", &["10.0.0.1", "192.168.0.0/16"]));
        assert!(!check_ip("192.169.1.5", &["192.168.0.0/16"]));
    }
}
