//! `Egulias\EmailValidator\Validation\DNSGetRecordWrapper` – PHP's dns_get_record() for the A, MX and AAAA
//! records DNSCheckValidation asks for, as a DNS query over UDP (TCP when truncated) to the nameservers
//! of /etc/resolv.conf. A missing name or type gives no records; a failed query (no answer, a server
//! failure) the error dns_get_record()'s warning turns into.

use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

use super::dns_records::{DNSRecords, DnsRecord};

/// DNS_A
pub const DNS_A: i32 = 1;
/// DNS_MX
pub const DNS_MX: i32 = 16384;
/// DNS_AAAA
pub const DNS_AAAA: i32 = 134217728;

/// What DNSCheckValidation asks the records from (DNSGetRecordWrapper, or a replacement in tests)
pub trait DNSGetRecord {
    /// getRecords($host, $type)
    fn get_records(&self, host: &str, type_: i32) -> DNSRecords;
}

/// `DNSGetRecordWrapper`.
#[derive(Default)]
pub struct DNSGetRecordWrapper;

impl DNSGetRecord for DNSGetRecordWrapper {
    /// getRecords($host, $type): dns_get_record() asks for each type in its order (A, …, MX, …, AAAA)
    fn get_records(&self, host: &str, type_: i32) -> DNSRecords {
        let mut records = vec![];
        for (flag, qtype) in [(DNS_A, 1u16), (DNS_MX, 15), (DNS_AAAA, 28)] {
            if type_ & flag == 0 {
                continue;
            }
            match query(host, qtype) {
                Ok(r) => records.extend(r),
                Err(()) => return DNSRecords::new(vec![], true),
            }
        }
        DNSRecords::new(records, false)
    }
}

/// the nameservers of /etc/resolv.conf (127.0.0.1 without any, as the resolver does)
fn nameservers() -> Vec<SocketAddr> {
    let conf = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    let mut out: Vec<SocketAddr> = conf
        .lines()
        .filter_map(|l| l.trim().strip_prefix("nameserver"))
        .filter_map(|ip| ip.trim().split('%').next()?.parse::<std::net::IpAddr>().ok())
        .map(|ip| SocketAddr::new(ip, 53))
        .collect();
    if out.is_empty() {
        out.push(SocketAddr::from(([127, 0, 0, 1], 53)));
    }
    out
}

/// the records of one type: Ok(empty) for NXDOMAIN / no data, Err for a failure
fn query(host: &str, qtype: u16) -> Result<Vec<DnsRecord>, ()> {
    let id: u16 = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1) & 0xffff) as u16;
    let mut q = vec![(id >> 8) as u8, id as u8, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in host.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(());
        }
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.push(0);
    q.extend_from_slice(&qtype.to_be_bytes());
    q.extend_from_slice(&[0, 1]);
    for server in nameservers() {
        // RES_DFLRETRY 2 tries, RES_TIMEOUT 5 s
        for _ in 0..2 {
            let Some(mut resp) = udp(&q, server) else { continue };
            if resp.len() < 12 || resp[0..2] != q[0..2] {
                continue;
            }
            if resp[2] & 0x02 != 0 {
                // truncated: the same query over TCP
                match tcp(&q, server) {
                    Some(r) => resp = r,
                    None => continue,
                }
            }
            return parse(&resp, qtype);
        }
    }
    Err(())
}

fn udp(q: &[u8], server: SocketAddr) -> Option<Vec<u8>> {
    let bind: SocketAddr = if server.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { (std::net::Ipv6Addr::UNSPECIFIED, 0).into() };
    let sock = UdpSocket::bind(bind).ok()?;
    sock.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    sock.send_to(q, server).ok()?;
    let mut buf = vec![0u8; 4096];
    let (n, _) = sock.recv_from(&mut buf).ok()?;
    buf.truncate(n);
    Some(buf)
}

fn tcp(q: &[u8], server: SocketAddr) -> Option<Vec<u8>> {
    use std::io::{Read, Write};
    let mut s = TcpStream::connect_timeout(&server, Duration::from_secs(5)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut msg = (q.len() as u16).to_be_bytes().to_vec();
    msg.extend_from_slice(q);
    s.write_all(&msg).ok()?;
    let mut len = [0u8; 2];
    s.read_exact(&mut len).ok()?;
    let mut buf = vec![0u8; u16::from_be_bytes(len) as usize];
    s.read_exact(&mut buf).ok()?;
    Some(buf)
}

/// a (possibly compressed) name at `pos`; the position after it
fn name(msg: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let mut labels = vec![];
    let mut end = None;
    let mut jumps = 0;
    loop {
        let len = *msg.get(pos)? as usize;
        if len & 0xc0 == 0xc0 {
            let ptr = ((len & 0x3f) << 8) | *msg.get(pos + 1)? as usize;
            end.get_or_insert(pos + 2);
            pos = ptr;
            jumps += 1;
            if jumps > 64 {
                return None;
            }
            continue;
        }
        if len == 0 {
            return Some((labels.join("."), end.unwrap_or(pos + 1)));
        }
        labels.push(String::from_utf8_lossy(msg.get(pos + 1..pos + 1 + len)?).into_owned());
        pos += 1 + len;
    }
}

/// the answers of the asked type (php_parserr() skips the others)
fn parse(msg: &[u8], qtype: u16) -> Result<Vec<DnsRecord>, ()> {
    let rcode = msg[3] & 0x0f;
    match rcode {
        0 => {}
        // NXDOMAIN: HOST_NOT_FOUND, no records
        3 => return Ok(vec![]),
        _ => return Err(()),
    }
    let qd = u16::from_be_bytes([msg[4], msg[5]]) as usize;
    let an = u16::from_be_bytes([msg[6], msg[7]]) as usize;
    let mut pos = 12;
    for _ in 0..qd {
        pos = name(msg, pos).ok_or(())?.1 + 4;
    }
    let mut out = vec![];
    for _ in 0..an {
        let (host, p) = name(msg, pos).ok_or(())?;
        let h = msg.get(p..p + 10).ok_or(())?;
        let (rtype, ttl, rdlen) = (u16::from_be_bytes([h[0], h[1]]), u32::from_be_bytes([h[4], h[5], h[6], h[7]]), u16::from_be_bytes([h[8], h[9]]) as usize);
        let rdata_at = p + 10;
        let rdata = msg.get(rdata_at..rdata_at + rdlen).ok_or(())?;
        pos = rdata_at + rdlen;
        if rtype != qtype {
            continue;
        }
        let mut r = DnsRecord { host, class: "IN".into(), ttl, ..Default::default() };
        match rtype {
            1 if rdata.len() == 4 => {
                r.type_ = Some("A".into());
                r.ip = Some(std::net::Ipv4Addr::new(rdata[0], rdata[1], rdata[2], rdata[3]).to_string());
            }
            28 if rdata.len() == 16 => {
                r.type_ = Some("AAAA".into());
                let b: [u8; 16] = rdata.try_into().map_err(|_| ())?;
                r.ipv6 = Some(std::net::Ipv6Addr::from(b).to_string());
            }
            15 if rdata.len() >= 3 => {
                r.type_ = Some("MX".into());
                r.pri = Some(u16::from_be_bytes([rdata[0], rdata[1]]));
                r.target = Some(name(msg, rdata_at + 2).ok_or(())?.0);
            }
            _ => continue,
        }
        out.push(r);
    }
    Ok(out)
}
