//! `Egulias\EmailValidator\Validation\DNSRecords` – the records dns_get_record() gave, or an error

/// One record of dns_get_record(): the keys DNSCheckValidation reads (`type`, `target`) and the others PHP
/// sets for A, AAAA and MX records
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DnsRecord {
    /// `host`.
    pub host: String,
    /// `class` (`IN`).
    pub class: String,
    /// `ttl`.
    pub ttl: u32,
    /// `type` (None: a record without it)
    pub type_: Option<String>,
    /// A: `ip`
    pub ip: Option<String>,
    /// AAAA: `ipv6`
    pub ipv6: Option<String>,
    /// MX: `pri`
    pub pri: Option<u16>,
    /// MX: `target`
    pub target: Option<String>,
}

/// `DNSRecords`: the records of a lookup and whether it failed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DNSRecords {
    records: Vec<DnsRecord>,
    error: bool,
}

impl DNSRecords {
    /// __construct($records, $error = false)
    pub fn new(records: Vec<DnsRecord>, error: bool) -> DNSRecords {
        DNSRecords { records, error }
    }

    /// getRecords()
    pub fn get_records(&self) -> &[DnsRecord] {
        &self.records
    }

    /// withError()
    pub fn with_error(&self) -> bool {
        self.error
    }
}
