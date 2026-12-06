//! `Embed\Http\IpClassifier` – is an address public; canonical forms of IP literals (inet_aton
//! spellings included)

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const IPV4_NETWORKS: &[(&str, u32)] = &[
    ("0.0.0.0", 8),
    ("10.0.0.0", 8),
    ("100.64.0.0", 10),
    ("127.0.0.0", 8),
    ("169.254.0.0", 16),
    ("172.16.0.0", 12),
    ("192.0.0.0", 24),
    ("192.0.2.0", 24),
    ("192.88.99.0", 24),
    ("192.168.0.0", 16),
    ("198.18.0.0", 15),
    ("198.51.100.0", 24),
    ("203.0.113.0", 24),
    ("224.0.0.0", 4),
    ("240.0.0.0", 4),
    ("255.255.255.255", 32),
];

const IPV6_NETWORKS: &[(&str, u32)] = &[
    ("::", 128),
    ("::1", 128),
    ("fc00::", 7),
    ("fe80::", 10),
    ("fec0::", 10),
    ("ff00::", 8),
    ("2001:db8::", 32),
    ("100::", 64),
    // Teredo: the whole prefix, not the embedded IPv4
    ("2001::", 32),
    ("64:ff9b:1::", 48),
];

/// `Embed\Http\IpClassifier`: whether an IP address is public.
pub struct IpClassifier;

fn unwrap(value: &str) -> &str {
    if value.len() >= 2 && value.starts_with('[') && value.ends_with(']') {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

/// inet_pton()
fn pack_text(ip: &str) -> Option<Vec<u8>> {
    match ip.parse::<IpAddr>().ok()? {
        IpAddr::V4(a) => Some(a.octets().to_vec()),
        IpAddr::V6(a) => Some(a.octets().to_vec()),
    }
}

fn in_cidr(packed: &[u8], network: &str, bits: u32) -> bool {
    let Some(net) = pack_text(network) else { return false };
    if net.len() != packed.len() {
        return false;
    }
    let full = (bits / 8) as usize;
    if full > 0 && packed[..full] != net[..full] {
        return false;
    }
    let rem = bits % 8;
    if rem == 0 {
        return true;
    }
    let mask = (0xFFu32 << (8 - rem)) as u8;
    (packed[full] & mask) == (net[full] & mask)
}

fn in_networks(packed: &[u8], networks: &[(&str, u32)]) -> bool {
    networks.iter().any(|(n, b)| in_cidr(packed, n, *b))
}

const MAPPED: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff];

fn embedded_ipv4(packed: &[u8]) -> Option<Vec<u8>> {
    if packed.len() != 16 {
        return None;
    }
    // IPv4-mapped (::ffff:0:0/96)
    if packed[..12] == MAPPED {
        return Some(packed[12..].to_vec());
    }
    // NAT64 well-known prefix 64:ff9b::/96
    let nat64 = pack_text("64:ff9b::").unwrap();
    if packed[..12] == nat64[..12] {
        return Some(packed[12..].to_vec());
    }
    // 6to4, 2002::/16
    if packed[..2] == [0x20, 0x02] {
        return Some(packed[2..6].to_vec());
    }
    // Deprecated IPv4-compatible addresses, ::/96
    if packed[..12] == [0u8; 12] {
        return Some(packed[12..].to_vec());
    }
    None
}

/// parseComponent(): hex (0x…), octal (0…) or decimal
fn parse_component(part: &str) -> Option<f64> {
    if part.is_empty() {
        return None;
    }
    if part.len() >= 2 && part[..2].eq_ignore_ascii_case("0x") {
        let hex = &part[2..];
        if hex.is_empty() || hex.len() > 8 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        return Some(u64::from_str_radix(hex, 16).ok()? as f64);
    }
    if part.len() > 1 && part.starts_with('0') {
        if part.len() > 11 || !part.bytes().all(|c| (b'0'..=b'7').contains(&c)) {
            return None;
        }
        return Some(u64::from_str_radix(part, 8).ok()? as f64);
    }
    if !part.bytes().all(|c| c.is_ascii_digit()) || part.len() > 10 {
        return None;
    }
    part.parse::<f64>().ok()
}

fn split(value: f64, width: usize) -> Option<[u8; 4]> {
    let limit = [0.0, 255.0, 65535.0, 16777215.0, 4294967295.0][width];
    if value < 0.0 || value > limit {
        return None;
    }
    let mut bytes = [0u8; 4];
    let mut remaining = value;
    for i in (4 - width..4).rev() {
        bytes[i] = (remaining % 256.0) as u8;
        remaining = (remaining / 256.0).floor();
    }
    Some(bytes)
}

/// inetAton(): glibc inet_aton spellings (1 to 4 hex / octal / decimal parts)
fn inet_aton(host: &str) -> Option<String> {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let numbers: Vec<f64> = parts.iter().map(|p| parse_component(p)).collect::<Option<_>>()?;
    let b = match numbers.len() {
        1 => split(numbers[0], 4)?,
        2 => {
            if numbers[0] > 255.0 {
                return None;
            }
            let r = split(numbers[1], 3)?;
            [numbers[0] as u8, r[1], r[2], r[3]]
        }
        3 => {
            if numbers[0] > 255.0 || numbers[1] > 255.0 {
                return None;
            }
            let r = split(numbers[2], 2)?;
            [numbers[0] as u8, numbers[1] as u8, r[2], r[3]]
        }
        _ => {
            if numbers.iter().any(|n| *n > 255.0) {
                return None;
            }
            [numbers[0] as u8, numbers[1] as u8, numbers[2] as u8, numbers[3] as u8]
        }
    };
    Some(format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]))
}

impl IpClassifier {
    /// isPublic()
    pub fn is_public(ip: &str) -> bool {
        let Some(packed) = Self::pack(ip) else { return false };
        if packed.len() == 4 {
            return !in_networks(&packed, IPV4_NETWORKS);
        }
        if let Some(e) = embedded_ipv4(&packed) {
            return !in_networks(&e, IPV4_NETWORKS);
        }
        !in_networks(&packed, IPV6_NETWORKS)
    }

    /// canonical(): the textual form of an IP literal, None for a host name
    pub fn canonical(value: &str) -> Option<String> {
        let value = unwrap(value);
        if value.is_empty() {
            return None;
        }
        if let Ok(ip) = value.parse::<IpAddr>() {
            return Some(match ip {
                IpAddr::V4(a) => a.to_string(),
                IpAddr::V6(a) => format_v6(a),
            });
        }
        inet_aton(value)
    }

    /// equals(): IPv4 and its IPv4-mapped IPv6 form compare equal
    pub fn equals(left: &str, right: &str) -> bool {
        let (Some(a), Some(b)) = (Self::pack(left), Self::pack(right)) else { return false };
        if a == b {
            return true;
        }
        let v4 = |p: &[u8]| -> Option<Vec<u8>> {
            if p.len() == 4 {
                Some(p.to_vec())
            } else if p.len() == 16 && p[..12] == MAPPED {
                Some(p[12..].to_vec())
            } else {
                None
            }
        };
        v4(&a).is_some() && v4(&a) == v4(&b)
    }

    fn pack(ip: &str) -> Option<Vec<u8>> {
        pack_text(&Self::canonical(ip)?)
    }
}

/// inet_ntop() of an IPv6 address (dotted tail for IPv4-mapped / compatible addresses as glibc)
fn format_v6(a: Ipv6Addr) -> String {
    let o = a.octets();
    if o[..12] == MAPPED {
        return format!("::ffff:{}", Ipv4Addr::new(o[12], o[13], o[14], o[15]));
    }
    a.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies() {
        assert!(!IpClassifier::is_public("127.0.0.1"));
        assert!(!IpClassifier::is_public("0x7f.1"));
        assert_eq!(IpClassifier::canonical("0x7f.1").as_deref(), Some("127.0.0.1"));
        assert_eq!(IpClassifier::canonical("2130706433").as_deref(), Some("127.0.0.1"));
        assert_eq!(IpClassifier::canonical("example.com"), None);
        assert!(!IpClassifier::is_public("::ffff:10.0.0.1"));
        assert!(IpClassifier::is_public("8.8.8.8"));
        assert!(IpClassifier::is_public("2a00:1450::1"));
        assert!(IpClassifier::equals("1.2.3.4", "::ffff:1.2.3.4"));
    }
}
