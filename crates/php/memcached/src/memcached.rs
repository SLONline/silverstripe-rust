//! `\Memcached` (php-memcached 3.4 on libmemcached-awesome 1.1): servers with libmemcached's server
//! selection, the binary and the text protocol, SASL PLAIN, the extension's value flags (strings,
//! longs, doubles, bools and serialized values), FastLZ and zlib compression, get/set/delete/flush,
//! increment/decrement, cas, touch and getStats, and the result codes and messages PHP reports. The
//! reference build has igbinary and JSON but neither msgpack nor zstd.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};

use crate::fastlz;

/// the class constants of `\Memcached` (as ReflectionClass::getConstants() lists them, without the
/// HAVE_* flags)
pub const CONSTANTS: &[(&str, i64)] = &[
    ("LIBMEMCACHED_VERSION_HEX", 16781316),
    ("OPT_COMPRESSION", -1001),
    ("OPT_COMPRESSION_TYPE", -1004),
    ("OPT_COMPRESSION_LEVEL", -1007),
    ("OPT_PREFIX_KEY", -1002),
    ("OPT_SERIALIZER", -1003),
    ("OPT_USER_FLAGS", -1006),
    ("OPT_STORE_RETRY_COUNT", -1005),
    ("OPT_ITEM_SIZE_LIMIT", -1008),
    ("OPT_HASH", 2),
    ("HASH_DEFAULT", 0),
    ("HASH_MD5", 1),
    ("HASH_CRC", 2),
    ("HASH_FNV1_64", 3),
    ("HASH_FNV1A_64", 4),
    ("HASH_FNV1_32", 5),
    ("HASH_FNV1A_32", 6),
    ("HASH_HSIEH", 7),
    ("HASH_MURMUR", 8),
    ("OPT_DISTRIBUTION", 9),
    ("DISTRIBUTION_MODULA", 0),
    ("DISTRIBUTION_CONSISTENT", 1),
    ("DISTRIBUTION_VIRTUAL_BUCKET", 6),
    ("OPT_LIBKETAMA_COMPATIBLE", 16),
    ("OPT_LIBKETAMA_HASH", 17),
    ("OPT_TCP_KEEPALIVE", 32),
    ("OPT_BUFFER_WRITES", 10),
    ("OPT_BINARY_PROTOCOL", 18),
    ("OPT_NO_BLOCK", 0),
    ("OPT_TCP_NODELAY", 1),
    ("OPT_SOCKET_SEND_SIZE", 4),
    ("OPT_SOCKET_RECV_SIZE", 5),
    ("OPT_CONNECT_TIMEOUT", 14),
    ("OPT_RETRY_TIMEOUT", 15),
    ("OPT_DEAD_TIMEOUT", 36),
    ("OPT_SEND_TIMEOUT", 19),
    ("OPT_RECV_TIMEOUT", 20),
    ("OPT_POLL_TIMEOUT", 8),
    ("OPT_CACHE_LOOKUPS", 6),
    ("OPT_SERVER_FAILURE_LIMIT", 21),
    ("OPT_AUTO_EJECT_HOSTS", 28),
    ("OPT_HASH_WITH_PREFIX_KEY", 25),
    ("OPT_NOREPLY", 26),
    ("OPT_SORT_HOSTS", 12),
    ("OPT_VERIFY_KEY", 13),
    ("OPT_USE_UDP", 27),
    ("OPT_NUMBER_OF_REPLICAS", 29),
    ("OPT_RANDOMIZE_REPLICA_READ", 30),
    ("OPT_REMOVE_FAILED_SERVERS", 35),
    ("OPT_SERVER_TIMEOUT_LIMIT", 37),
    ("RES_SUCCESS", 0),
    ("RES_FAILURE", 1),
    ("RES_HOST_LOOKUP_FAILURE", 2),
    ("RES_CONNECTION_FAILURE", 3),
    ("RES_CONNECTION_BIND_FAILURE", 4),
    ("RES_WRITE_FAILURE", 5),
    ("RES_READ_FAILURE", 6),
    ("RES_UNKNOWN_READ_FAILURE", 7),
    ("RES_PROTOCOL_ERROR", 8),
    ("RES_CLIENT_ERROR", 9),
    ("RES_SERVER_ERROR", 10),
    ("RES_DATA_EXISTS", 12),
    ("RES_DATA_DOES_NOT_EXIST", 13),
    ("RES_NOTSTORED", 14),
    ("RES_STORED", 15),
    ("RES_NOTFOUND", 16),
    ("RES_PARTIAL_READ", 18),
    ("RES_SOME_ERRORS", 19),
    ("RES_NO_SERVERS", 20),
    ("RES_END", 21),
    ("RES_DELETED", 22),
    ("RES_VALUE", 23),
    ("RES_STAT", 24),
    ("RES_ITEM", 25),
    ("RES_ERRNO", 26),
    ("RES_FAIL_UNIX_SOCKET", 27),
    ("RES_NOT_SUPPORTED", 28),
    ("RES_NO_KEY_PROVIDED", 29),
    ("RES_FETCH_NOTFINISHED", 30),
    ("RES_TIMEOUT", 31),
    ("RES_BUFFERED", 32),
    ("RES_BAD_KEY_PROVIDED", 33),
    ("RES_INVALID_HOST_PROTOCOL", 34),
    ("RES_SERVER_MARKED_DEAD", 35),
    ("RES_UNKNOWN_STAT_KEY", 36),
    ("RES_INVALID_ARGUMENTS", 38),
    ("RES_PARSE_ERROR", 43),
    ("RES_PARSE_USER_ERROR", 44),
    ("RES_DEPRECATED", 45),
    ("RES_IN_PROGRESS", 46),
    ("RES_MAXIMUM_RETURN", 49),
    ("RES_MEMORY_ALLOCATION_FAILURE", 17),
    ("RES_CONNECTION_SOCKET_CREATE_FAILURE", 11),
    ("RES_E2BIG", 37),
    ("RES_KEY_TOO_BIG", 39),
    ("RES_SERVER_TEMPORARILY_DISABLED", 47),
    ("RES_SERVER_MEMORY_ALLOCATION_FAILURE", 48),
    ("RES_AUTH_PROBLEM", 40),
    ("RES_AUTH_FAILURE", 41),
    ("RES_AUTH_CONTINUE", 42),
    ("RES_PAYLOAD_FAILURE", -1001),
    ("SERIALIZER_PHP", 1),
    ("SERIALIZER_IGBINARY", 2),
    ("SERIALIZER_JSON", 3),
    ("SERIALIZER_JSON_ARRAY", 4),
    ("SERIALIZER_MSGPACK", 5),
    ("COMPRESSION_FASTLZ", 2),
    ("COMPRESSION_ZLIB", 1),
    ("COMPRESSION_ZSTD", 3),
    ("GET_PRESERVE_ORDER", 1),
    ("GET_EXTENDED", 2),
];

/// `\Memcached::<name>`
pub fn constant(name: &str) -> Option<i64> {
    CONSTANTS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

pub const OPT_COMPRESSION: i64 = -1001;
pub const OPT_PREFIX_KEY: i64 = -1002;
pub const OPT_SERIALIZER: i64 = -1003;
pub const OPT_COMPRESSION_TYPE: i64 = -1004;
pub const OPT_STORE_RETRY_COUNT: i64 = -1005;
pub const OPT_USER_FLAGS: i64 = -1006;
pub const OPT_COMPRESSION_LEVEL: i64 = -1007;
pub const OPT_ITEM_SIZE_LIMIT: i64 = -1008;
pub const OPT_NO_BLOCK: i64 = 0;
pub const OPT_TCP_NODELAY: i64 = 1;
pub const OPT_HASH: i64 = 2;
pub const OPT_POLL_TIMEOUT: i64 = 8;
pub const OPT_DISTRIBUTION: i64 = 9;
pub const OPT_SUPPORT_CAS: i64 = 7;
/// Memcached::OPT_VERIFY_KEY (MEMCACHED_BEHAVIOR_VERIFY_KEY)
pub const OPT_VERIFY_KEY: i64 = 13;
pub const OPT_SORT_HOSTS: i64 = 12;
pub const OPT_CONNECT_TIMEOUT: i64 = 14;
pub const OPT_RETRY_TIMEOUT: i64 = 15;
pub const OPT_LIBKETAMA_COMPATIBLE: i64 = 16;
pub const OPT_LIBKETAMA_HASH: i64 = 17;
pub const OPT_BINARY_PROTOCOL: i64 = 18;
pub const OPT_SEND_TIMEOUT: i64 = 19;
pub const OPT_RECV_TIMEOUT: i64 = 20;
pub const OPT_HASH_WITH_PREFIX_KEY: i64 = 25;
pub const SERIALIZER_PHP: i64 = 1;
pub const SERIALIZER_IGBINARY: i64 = 2;
pub const SERIALIZER_JSON: i64 = 3;
pub const SERIALIZER_JSON_ARRAY: i64 = 4;
pub const GET_EXTENDED: i64 = 2;
/// MEMC_RES_PAYLOAD_FAILURE
pub const RES_PAYLOAD_FAILURE: i32 = -1001;
pub const COMPRESSION_ZLIB: i64 = 1;
pub const COMPRESSION_FASTLZ: i64 = 2;
pub const RES_SUCCESS: i32 = 0;
pub const RES_NOTFOUND: i32 = 16;

// memcached_server_distribution_t
const DISTRIBUTION_MODULA: i64 = 0;
/// MEMCACHED_BEHAVIOR_MAX
const BEHAVIOR_MAX: i64 = 38;
const DISTRIBUTION_CONSISTENT: i64 = 1;
const DISTRIBUTION_CONSISTENT_KETAMA: i64 = 2;
const DISTRIBUTION_RANDOM: i64 = 3;
const DISTRIBUTION_CONSISTENT_KETAMA_SPY: i64 = 4;
const DISTRIBUTION_CONSISTENT_WEIGHTED: i64 = 5;

// memcached_return_t
const MEMCACHED_SUCCESS: i32 = 0;
const MEMCACHED_HOST_LOOKUP_FAILURE: i32 = 2;
const MEMCACHED_CONNECTION_FAILURE: i32 = 3;
const MEMCACHED_WRITE_FAILURE: i32 = 5;
const MEMCACHED_READ_FAILURE: i32 = 6;
const MEMCACHED_UNKNOWN_READ_FAILURE: i32 = 7;
const MEMCACHED_PROTOCOL_ERROR: i32 = 8;
const MEMCACHED_CLIENT_ERROR: i32 = 9;
const MEMCACHED_SERVER_ERROR: i32 = 10;
const MEMCACHED_ERROR: i32 = 11;
const MEMCACHED_DATA_EXISTS: i32 = 12;
const MEMCACHED_NOTSTORED: i32 = 14;
const MEMCACHED_NOTFOUND: i32 = 16;
const MEMCACHED_MEMORY_ALLOCATION_FAILURE: i32 = 17;
const MEMCACHED_SOME_ERRORS: i32 = 19;
const MEMCACHED_NO_SERVERS: i32 = 20;
const MEMCACHED_TIMEOUT: i32 = 31;
const MEMCACHED_BAD_KEY_PROVIDED: i32 = 33;
const MEMCACHED_E2BIG: i32 = 37;
const MEMCACHED_INVALID_ARGUMENTS: i32 = 38;
const MEMCACHED_AUTH_FAILURE: i32 = 41;
const MEMCACHED_AUTH_CONTINUE: i32 = 42;
const MEMCACHED_SERVER_TEMPORARILY_DISABLED: i32 = 47;
const MEMCACHED_SERVER_MEMORY_ALLOCATION_FAILURE: i32 = 48;

/// memcached_strerror()
pub fn strerror(rc: i32) -> &'static str {
    match rc {
        0 => "SUCCESS",
        1 => "FAILURE",
        2 => "getaddrinfo() or getnameinfo() HOSTNAME LOOKUP FAILURE",
        3 => "CONNECTION FAILURE",
        5 => "WRITE FAILURE",
        6 => "READ FAILURE",
        7 => "UNKNOWN READ FAILURE",
        8 => "PROTOCOL ERROR",
        9 => "CLIENT ERROR",
        10 => "SERVER ERROR",
        11 => "ERROR was returned by server",
        12 => "CONNECTION DATA EXISTS",
        14 => "NOT STORED",
        16 => "NOT FOUND",
        17 => "MEMORY ALLOCATION FAILURE",
        19 => "SOME ERRORS WERE REPORTED",
        20 => "NO SERVERS DEFINED",
        28 => "ACTION NOT SUPPORTED",
        31 => "A TIMEOUT OCCURRED",
        33 => "A BAD KEY WAS PROVIDED/CHARACTERS OUT OF RANGE",
        37 => "ITEM TOO BIG",
        38 => "INVALID ARGUMENTS",
        41 => "AUTHENTICATION FAILURE",
        42 => "CONTINUE AUTHENTICATION",
        47 => "SERVER HAS FAILED AND IS DISABLED UNTIL TIMED RETRY",
        48 => "SERVER FAILED TO ALLOCATE OBJECT",
        _ => "INVALID memcached_return_t",
    }
}

/// s_memcached_return_is_error(status, strict = 1): all but SUCCESS, STORED, END, DELETED, STAT
/// and BUFFERED
fn is_error(rc: i32) -> bool {
    !matches!(rc, 0 | 15 | 21 | 22 | 24 | 32)
}

/// a libmemcached storage command (memcached_storage_action_t, and touch)
#[derive(Clone, Copy, PartialEq, Debug)]
enum StoreOp {
    Set,
    Add,
    Replace,
    Append,
    Prepend,
    Touch,
    /// a CAS with its token
    Cas(u64),
}

/// MEMCACHED_DEFAULT_PORT
const DEFAULT_PORT: u16 = 11211;
/// MEMCACHED_POINTS_PER_SERVER / MEMCACHED_POINTS_PER_SERVER_KETAMA
const POINTS_PER_SERVER: u32 = 100;
const POINTS_PER_SERVER_KETAMA: u32 = 160;
/// MEMC_OBJECT_KEY_MAX_LENGTH
const KEY_MAX_LENGTH: usize = 250;

// Payload value flags (MEMC_VAL_*)
const MEMC_MASK_TYPE: u32 = 0xf;
const MEMC_VAL_IS_STRING: u32 = 0;
const MEMC_VAL_IS_LONG: u32 = 1;
const MEMC_VAL_IS_DOUBLE: u32 = 2;
const MEMC_VAL_IS_BOOL: u32 = 3;
const MEMC_VAL_IS_SERIALIZED: u32 = 4;
const MEMC_VAL_IS_IGBINARY: u32 = 5;
const MEMC_VAL_IS_JSON: u32 = 6;
const MEMC_VAL_COMPRESSED: u32 = 1 << 0;
const MEMC_VAL_COMPRESSION_ZLIB: u32 = 1 << 1;
const MEMC_VAL_COMPRESSION_FASTLZ: u32 = 1 << 2;
const MEMC_VAL_COMPRESSION_ZSTD: u32 = 1 << 3;
const MEMC_MASK_INTERNAL: u32 = ((1 << 12) - 1) << 4;
const MEMC_MASK_USER: u32 = ((1 << 16) - 1) << 16;

fn memc_val_get_flags(flags: u32) -> u32 {
    (flags & MEMC_MASK_INTERNAL) >> 4
}

fn memc_val_has_flag(flags: u32, flag: u32) -> bool {
    memc_val_get_flags(flags) & flag == flag
}

/// an option value (the PHP value passed to setOption())
#[derive(Clone, Debug, PartialEq)]
pub enum OptValue {
    Int(i64),
    Bool(bool),
    Str(String),
}

impl OptValue {
    /// zval_get_long()
    pub fn as_int(&self) -> i64 {
        match self {
            OptValue::Int(i) => *i,
            OptValue::Bool(b) => *b as i64,
            OptValue::Str(s) => {
                let t = s.trim_start();
                let end = t.char_indices().take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))).count();
                t[..end].parse().unwrap_or(0)
            }
        }
    }
}

/// a value as the extension returns it, from the stored flags
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(Vec<u8>),
    Long(i64),
    Double(f64),
    Bool(bool),
    /// a serialized value (MEMC_VAL_IS_SERIALIZED, _IGBINARY, _JSON, _MSGPACK) with its type
    Serialized(u32, Vec<u8>),
}

/// a PHP value to store: the scalars the extension stores itself, anything else by the serializer
#[derive(Clone, Copy)]
pub enum Zval<'a> {
    Str(&'a [u8]),
    Long(i64),
    Double(f64),
    Bool(bool),
    Other(&'a dyn PhpSerialize),
}

/// the serializers of a non scalar value (None: the serializer fails)
pub trait PhpSerialize {
    /// php_var_serialize()
    fn php_serialize(&self) -> Option<Vec<u8>>;
    /// igbinary_serialize()
    fn igbinary_serialize(&self) -> Option<Vec<u8>>;
    /// php_json_encode($value, 0)
    fn json_encode(&self) -> Option<Vec<u8>>;
}

/// a value of getStats(): a long, a double or a string, as s_stat_execute_cb() types it
#[derive(Clone, Debug, PartialEq)]
pub enum StatValue {
    Long(i64),
    Double(f64),
    Str(String),
}

/// an item of get()/getMulti() with Memcached::GET_EXTENDED
#[derive(Clone, Debug, PartialEq)]
pub struct Extended {
    pub value: Value,
    pub cas: u64,
    /// the user flags (OPT_USER_FLAGS of the writer)
    pub flags: u32,
}

/// a result of deleteMulti(): true, or the result code
#[derive(Clone, Debug, PartialEq)]
pub enum DeleteResult {
    True,
    Code(i32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub weight: u32,
    next_retry: u64,
}

enum Stream {
    Tcp(TcpStream),
    Unix(UnixStream),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Stream::Tcp(s) => s.read(buf),
            Stream::Unix(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Stream::Tcp(s) => s.write(buf),
            Stream::Unix(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Stream::Tcp(s) => s.flush(),
            Stream::Unix(s) => s.flush(),
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// \Memcached
pub struct Memcached {
    servers: Vec<Server>,
    conns: HashMap<usize, BufReader<Stream>>,
    behaviors: HashMap<i64, i64>,
    distribution: i64,
    weighted_ketama: bool,
    key_hash: i64,
    distribution_hash: i64,
    continuum: Vec<(u32, u32)>,
    prefix_key: String,
    serializer: i64,
    compression: bool,
    compression_type: i64,
    compression_level: i64,
    user_flags: i64,
    store_retry_count: i64,
    item_size_limit: i64,
    sasl: Option<(String, String)>,
    result_code: i32,
    /// php.ini memcached.compression_threshold / compression_factor
    pub compression_threshold: usize,
    pub compression_factor: f64,
}

impl Default for Memcached {
    fn default() -> Self {
        Memcached::new(None)
    }
}

impl Memcached {
    /// new Memcached($persistent_id): the ini defaults of the reference install (memcached.serializer
    /// igbinary, compression_type fastlz, level 3, threshold 2000, factor 1.3)
    pub fn new(_persistent_id: Option<&str>) -> Memcached {
        Memcached {
            servers: vec![],
            conns: HashMap::new(),
            behaviors: HashMap::from([(OPT_RETRY_TIMEOUT, 2), (OPT_CONNECT_TIMEOUT, 4000), (OPT_POLL_TIMEOUT, 5000)]),
            distribution: DISTRIBUTION_MODULA,
            weighted_ketama: false,
            key_hash: 0,
            distribution_hash: 0,
            continuum: vec![],
            prefix_key: String::new(),
            serializer: SERIALIZER_IGBINARY,
            compression: true,
            compression_type: COMPRESSION_FASTLZ,
            compression_level: 3,
            user_flags: -1,
            store_retry_count: 0,
            item_size_limit: 0,
            sasl: None,
            result_code: MEMCACHED_SUCCESS,
            compression_threshold: 2000,
            compression_factor: 1.3,
        }
    }

    /// isPristine(): no persistent instance is shared here
    pub fn is_pristine(&self) -> bool {
        true
    }

    /// getResultCode()
    pub fn get_result_code(&self) -> i32 {
        self.result_code
    }

    /// getResultMessage()
    pub fn get_result_message(&self) -> String {
        strerror(self.result_code).to_string()
    }

    fn behavior(&self, opt: i64) -> i64 {
        self.behaviors.get(&opt).copied().unwrap_or(0)
    }

    /// getOption($option)
    pub fn get_option(&self, option: i64) -> OptValue {
        match option {
            OPT_COMPRESSION => OptValue::Bool(self.compression),
            OPT_COMPRESSION_TYPE => OptValue::Int(self.compression_type),
            OPT_COMPRESSION_LEVEL => OptValue::Int(self.compression_level),
            OPT_PREFIX_KEY => OptValue::Str(self.prefix_key.clone()),
            OPT_SERIALIZER => OptValue::Int(self.serializer),
            OPT_USER_FLAGS => OptValue::Int(self.user_flags),
            OPT_STORE_RETRY_COUNT => OptValue::Int(self.store_retry_count),
            OPT_ITEM_SIZE_LIMIT => OptValue::Int(self.item_size_limit),
            OPT_DISTRIBUTION => OptValue::Int(self.distribution),
            OPT_HASH => OptValue::Int(self.key_hash),
            OPT_LIBKETAMA_HASH => OptValue::Int(self.distribution_hash),
            OPT_LIBKETAMA_COMPATIBLE => OptValue::Int(self.weighted_ketama as i64),
            _ => OptValue::Int(self.behavior(option)),
        }
    }

    /// setOption($option, $value) (php_memc_set_option(): only a failure, the libmemcached behaviors
    /// and KETAMA_WEIGHTED touch the result code)
    pub fn set_option(&mut self, option: i64, value: OptValue) -> bool {
        let v = value.as_int();
        match option {
            OPT_COMPRESSION => self.compression = v != 0,
            OPT_COMPRESSION_TYPE => {
                if v != COMPRESSION_FASTLZ && v != COMPRESSION_ZLIB {
                    self.result_code = MEMCACHED_INVALID_ARGUMENTS;
                    return false;
                }
                self.compression_type = v;
            }
            OPT_COMPRESSION_LEVEL => self.compression_level = v,
            OPT_ITEM_SIZE_LIMIT => {
                // E_WARNING "ITEM_SIZE_LIMIT must be >= 0"
                if v < 0 {
                    return false;
                }
                self.item_size_limit = v;
            }
            OPT_PREFIX_KEY => {
                // zval_get_string(), then memcached_set_namespace() (strlen())
                let s = match value {
                    OptValue::Str(s) => s,
                    OptValue::Bool(b) => if b { "1".into() } else { String::new() },
                    _ => v.to_string(),
                };
                let s = s.split('\0').next().unwrap_or_default().to_string();
                if s.is_empty() {
                    self.prefix_key = s;
                    return true;
                }
                // memcached_key_test() with verify_key (the characters only over the text protocol)
                if s.len() >= 251 || (!self.binary() && s.bytes().any(|c| !c.is_ascii_graphic())) {
                    // E_WARNING "bad key provided"
                    self.result_code = MEMCACHED_INVALID_ARGUMENTS;
                    return false;
                }
                // MEMCACHED_KEY_TOO_BIG: not a failure to PHP, the prefix stays
                if s.len() > 127 {
                    return true;
                }
                self.prefix_key = s;
            }
            // MEMCACHED_BEHAVIOR_KETAMA_WEIGHTED
            OPT_LIBKETAMA_COMPATIBLE => {
                if v == 0 {
                    // MEMCACHED_BEHAVIOR_KETAMA, true; then PHP's own reset to the default hashes
                    // and modula
                    self.set_distribution(DISTRIBUTION_CONSISTENT_KETAMA);
                    self.key_hash = 0;
                    self.distribution_hash = 0;
                    self.set_distribution(DISTRIBUTION_MODULA);
                } else {
                    self.key_hash = 1;
                    self.distribution_hash = 1;
                    self.set_distribution(DISTRIBUTION_CONSISTENT_WEIGHTED);
                }
                self.result_code = MEMCACHED_SUCCESS;
            }
            OPT_SERIALIZER => {
                // igbinary and JSON are compiled in, msgpack is not
                if ![SERIALIZER_PHP, SERIALIZER_IGBINARY, SERIALIZER_JSON, SERIALIZER_JSON_ARRAY].contains(&v) {
                    // E_WARNING "invalid serializer provided"
                    self.serializer = SERIALIZER_PHP;
                    self.result_code = MEMCACHED_INVALID_ARGUMENTS;
                    return false;
                }
                self.serializer = v;
            }
            OPT_USER_FLAGS => {
                if v < 0 {
                    self.user_flags = -1;
                    return true;
                }
                // E_WARNING "MEMC_OPT_USER_FLAGS must be < 65535"
                if v > 0xffff {
                    return false;
                }
                self.user_flags = v;
            }
            OPT_STORE_RETRY_COUNT => self.store_retry_count = v,
            _ => {
                // a libmemcached behavior
                if option < 0 || option >= BEHAVIOR_MAX {
                    self.result_code = MEMCACHED_INVALID_ARGUMENTS;
                    return false;
                }
                // unchanged: not set again
                if self.behavior_get(option) == v {
                    return true;
                }
                let rc = match option {
                    OPT_DISTRIBUTION => {
                        if !(0..=6).contains(&v) {
                            MEMCACHED_INVALID_ARGUMENTS
                        } else {
                            self.set_distribution(v);
                            MEMCACHED_SUCCESS
                        }
                    }
                    OPT_HASH => {
                        self.key_hash = v;
                        MEMCACHED_SUCCESS
                    }
                    OPT_LIBKETAMA_HASH => {
                        self.distribution_hash = v;
                        self.run_distribution();
                        MEMCACHED_SUCCESS
                    }
                    _ => {
                        self.behaviors.insert(option, v);
                        if option == OPT_SORT_HOSTS {
                            self.run_distribution();
                        }
                        MEMCACHED_SUCCESS
                    }
                };
                self.result_code = rc;
                if rc != MEMCACHED_SUCCESS {
                    // E_WARNING "error setting memcached option: ..."
                    return false;
                }
            }
        }
        true
    }

    /// memcached_behavior_get() of the behaviors kept apart
    fn behavior_get(&self, option: i64) -> i64 {
        match option {
            OPT_DISTRIBUTION => self.distribution,
            OPT_HASH => self.key_hash,
            OPT_LIBKETAMA_HASH => self.distribution_hash,
            _ => self.behavior(option),
        }
    }

    /// setOptions($options): false when one of them fails
    pub fn set_options(&mut self, options: &[(i64, OptValue)]) -> bool {
        let mut ok = true;
        for (k, v) in options {
            ok &= self.set_option(*k, v.clone());
        }
        ok
    }

    /// memcached_behavior_set_distribution()
    fn set_distribution(&mut self, distribution: i64) {
        match distribution {
            DISTRIBUTION_CONSISTENT | DISTRIBUTION_CONSISTENT_KETAMA => self.weighted_ketama = false,
            DISTRIBUTION_CONSISTENT_WEIGHTED => self.weighted_ketama = true,
            _ => {}
        }
        self.distribution = distribution;
        self.run_distribution();
    }

    fn is_consistent(&self) -> bool {
        matches!(self.distribution, DISTRIBUTION_CONSISTENT | DISTRIBUTION_CONSISTENT_KETAMA | DISTRIBUTION_CONSISTENT_KETAMA_SPY | DISTRIBUTION_CONSISTENT_WEIGHTED)
    }

    /// addServer($host, $port, $weight)
    pub fn add_server(&mut self, host: &str, port: u16, weight: u32) -> bool {
        self.add_servers(&[(host.to_string(), port, weight)])
    }

    /// addServers($servers) (memcached_server_add_with_weight / _unix_socket_with_weight)
    pub fn add_servers(&mut self, servers: &[(String, u16, u32)]) -> bool {
        for (host, port, weight) in servers {
            let host = if host.is_empty() { "localhost".to_string() } else { host.clone() };
            let port = if host.starts_with('/') { 0 } else if *port == 0 { DEFAULT_PORT } else { *port };
            self.servers.push(Server { host, port, weight: if *weight == 0 { 1 } else { *weight }, next_retry: 0 });
            if *weight > 1 && self.is_consistent() {
                self.weighted_ketama = true;
            }
        }
        self.run_distribution();
        true
    }

    /// getServerList()
    pub fn get_server_list(&self) -> Vec<(String, u16, u32)> {
        self.servers.iter().map(|s| (s.host.clone(), s.port, s.weight)).collect()
    }

    /// resetServerList()
    pub fn reset_server_list(&mut self) -> bool {
        self.servers.clear();
        self.conns.clear();
        self.continuum.clear();
        true
    }

    /// setSaslAuthData($username, $password)
    pub fn set_sasl_auth_data(&mut self, username: &str, password: &str) -> bool {
        self.sasl = Some((username.into(), password.into()));
        true
    }

    /// run_distribution()
    fn run_distribution(&mut self) {
        if self.behavior(OPT_SORT_HOSTS) != 0 {
            self.servers.sort_by(|a, b| a.host.as_bytes().cmp(b.host.as_bytes()).then(a.port.cmp(&b.port)));
        }
        if self.is_consistent() {
            self.update_continuum();
        }
    }

    /// update_continuum() (no auto ejection: every server is live)
    fn update_continuum(&mut self) {
        let live_servers = self.servers.len() as u32;
        self.continuum.clear();
        if live_servers == 0 {
            return;
        }
        let total_weight: u64 = if self.weighted_ketama { self.servers.iter().map(|s| s.weight as u64).sum() } else { 0 };
        for (host_index, server) in self.servers.iter().enumerate() {
            let mut pointer_per_server = POINTS_PER_SERVER;
            let mut pointer_per_hash = 1;
            if self.weighted_ketama {
                let pct = server.weight as f32 / total_weight as f32;
                pointer_per_server = ((pct * POINTS_PER_SERVER_KETAMA as f32 / 4.0 * live_servers as f32 + 0.0000000001f32).floor() as u32) * 4;
                pointer_per_hash = 4;
            }
            let spy = self.distribution == DISTRIBUTION_CONSISTENT_KETAMA_SPY;
            for pointer_index in 0..pointer_per_server / pointer_per_hash {
                let sort_host = if spy {
                    format!("/{}:{}-{}", server.host, server.port, pointer_index)
                } else if server.port == DEFAULT_PORT {
                    format!("{}-{}", server.host, pointer_index)
                } else {
                    format!("{}:{}-{}", server.host, server.port, pointer_index)
                };
                if self.weighted_ketama {
                    let digest = Md5::digest(sort_host.as_bytes());
                    for x in 0..pointer_per_hash as usize {
                        let d = &digest[x * 4..x * 4 + 4];
                        let value = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
                        self.continuum.push((value, host_index as u32));
                    }
                } else {
                    self.continuum.push((hashkit_digest(self.distribution_hash, sort_host.as_bytes()), host_index as u32));
                }
            }
        }
        self.continuum.sort();
    }

    /// the server index and the payload of a key and value (for the comparisons with PHP)
    #[doc(hidden)]
    pub fn debug_server_index(&self, key: &str) -> usize {
        self.server_index(key.as_bytes())
    }

    #[doc(hidden)]
    pub fn debug_payload(&self, value: &[u8]) -> (Vec<u8>, u32) {
        self.payload(value)
    }

    /// memcached_generate_hash(): the index of the server of a key
    fn server_index(&self, key: &[u8]) -> usize {
        if self.servers.len() == 1 {
            return 0;
        }
        let hash = if self.behavior(OPT_HASH_WITH_PREFIX_KEY) != 0 {
            let mut k = self.prefix_key.as_bytes().to_vec();
            k.extend_from_slice(key);
            hashkit_digest(self.key_hash, &k)
        } else {
            hashkit_digest(self.key_hash, key)
        };
        match self.distribution {
            DISTRIBUTION_CONSISTENT | DISTRIBUTION_CONSISTENT_WEIGHTED | DISTRIBUTION_CONSISTENT_KETAMA | DISTRIBUTION_CONSISTENT_KETAMA_SPY => {
                let i = self.continuum.partition_point(|(v, _)| *v < hash);
                let i = if i == self.continuum.len() { 0 } else { i };
                self.continuum[i].1 as usize
            }
            DISTRIBUTION_RANDOM => (now() as usize) % self.servers.len(),
            _ => hash as usize % self.servers.len(),
        }
    }

    fn binary(&self) -> bool {
        self.behavior(OPT_BINARY_PROTOCOL) != 0
    }

    /// the connection to a server (connecting, and authenticating with SASL, when there is none): Err is
    /// the result code
    fn conn(&mut self, index: usize) -> Result<&mut BufReader<Stream>, i32> {
        if !self.conns.contains_key(&index) {
            let server = &self.servers[index];
            if server.next_retry > now() {
                return Err(MEMCACHED_SERVER_TEMPORARILY_DISABLED);
            }
            let timeout = Duration::from_millis(self.behavior(OPT_CONNECT_TIMEOUT).max(1) as u64);
            let poll = Duration::from_millis(self.behavior(OPT_POLL_TIMEOUT).max(1) as u64);
            let stream = if server.host.starts_with('/') {
                UnixStream::connect(&server.host).map(|s| {
                    let _ = s.set_read_timeout(Some(poll));
                    Stream::Unix(s)
                })
            } else {
                let addrs: Vec<_> = match (server.host.as_str(), server.port).to_socket_addrs() {
                    Ok(a) => a.collect(),
                    Err(_) => return Err(self.fail(index, MEMCACHED_HOST_LOOKUP_FAILURE)),
                };
                let mut last = Err(std::io::Error::other("no address"));
                for a in addrs {
                    last = TcpStream::connect_timeout(&a, timeout);
                    if last.is_ok() {
                        break;
                    }
                }
                last.map(|s| {
                    let _ = s.set_nodelay(self.behavior(OPT_TCP_NODELAY) != 0);
                    let _ = s.set_read_timeout(Some(poll));
                    Stream::Tcp(s)
                })
            };
            let Ok(stream) = stream else {
                return Err(self.fail(index, MEMCACHED_CONNECTION_FAILURE));
            };
            let mut reader = BufReader::new(stream);
            if let Some((user, pass)) = self.sasl.clone() {
                // SASL PLAIN: "\0user\0pass"
                let mut v = vec![0u8];
                v.extend_from_slice(user.as_bytes());
                v.push(0);
                v.extend_from_slice(pass.as_bytes());
                let status = bin_send(reader.get_mut(), 0x21, b"PLAIN", b"", &v).and_then(|_| bin_read(&mut reader)).map(|r| r.status);
                match status {
                    Ok(0) => {}
                    Ok(_) => return Err(MEMCACHED_AUTH_FAILURE),
                    Err(rc) => return Err(self.fail(index, rc)),
                }
            }
            self.conns.insert(index, reader);
        }
        Ok(self.conns.get_mut(&index).unwrap())
    }

    /// a server that failed: its connection is dropped and it isn't tried before the retry timeout
    fn fail(&mut self, index: usize, rc: i32) -> i32 {
        self.conns.remove(&index);
        if matches!(rc, MEMCACHED_CONNECTION_FAILURE | MEMCACHED_HOST_LOOKUP_FAILURE | MEMCACHED_WRITE_FAILURE | MEMCACHED_READ_FAILURE | MEMCACHED_UNKNOWN_READ_FAILURE | MEMCACHED_TIMEOUT) {
            self.servers[index].next_retry = now() + self.behavior(OPT_RETRY_TIMEOUT).max(0) as u64;
        }
        rc
    }

    /// s_memc_valid_key_binary() / s_memc_valid_key_ascii()
    fn valid_key(&self, key: &str) -> bool {
        // s_memc_object_key_max_length(): less the prefix
        if key.is_empty() || key.len() > KEY_MAX_LENGTH.saturating_sub(self.prefix_key.len()) {
            return false;
        }
        // isspace() of the C locale
        let space = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
        if self.binary() {
            // s_memc_valid_key_binary()
            !key.bytes().any(|c| c == b'\n')
        } else if self.behavior(OPT_VERIFY_KEY) != 0 {
            key.bytes().all(|c| c.is_ascii_graphic() && !space(c))
        } else {
            !key.bytes().any(space)
        }
    }

    /// s_zval_to_payload(): the payload and its flags (a string compressed at the threshold); None
    /// where the serializer fails
    fn zval_to_payload(&self, value: Zval) -> Option<(Vec<u8>, u32)> {
        let mut should_compress = self.compression;
        let (mut payload, mut flags) = match value {
            Zval::Str(s) => (s.to_vec(), MEMC_VAL_IS_STRING),
            Zval::Long(l) => {
                should_compress = false;
                (l.to_string().into_bytes(), MEMC_VAL_IS_LONG)
            }
            Zval::Double(d) => {
                should_compress = false;
                (g_fmt(d).into_bytes(), MEMC_VAL_IS_DOUBLE)
            }
            Zval::Bool(b) => {
                should_compress = false;
                (if b { b"1".to_vec() } else { vec![] }, MEMC_VAL_IS_BOOL)
            }
            // s_serialize_value()
            Zval::Other(v) => match self.serializer {
                SERIALIZER_IGBINARY => (v.igbinary_serialize()?, MEMC_VAL_IS_IGBINARY),
                SERIALIZER_JSON | SERIALIZER_JSON_ARRAY => (v.json_encode()?, MEMC_VAL_IS_JSON),
                _ => (v.php_serialize()?, MEMC_VAL_IS_SERIALIZED),
            },
        };
        // turn off compression for values below the threshold
        if payload.is_empty() || payload.len() < self.compression_threshold {
            should_compress = false;
        }
        if should_compress {
            if let Some((compressed, type_flag)) = self.compress(&payload) {
                flags |= ((MEMC_VAL_COMPRESSED | type_flag) << 4) & MEMC_MASK_INTERNAL;
                payload = compressed;
            }
        }
        if self.user_flags >= 0 {
            flags |= ((self.user_flags as u32) << 16) & MEMC_MASK_USER;
        }
        Some((payload, flags))
    }

    /// the payload of a string value
    fn payload(&self, value: &[u8]) -> (Vec<u8>, u32) {
        self.zval_to_payload(Zval::Str(value)).expect("a string is not serialized")
    }

    /// s_compress_value(): the stored length (little-endian) and the compressed data, with its
    /// compression flag; None where it fails or the value ends up too large
    fn compress(&self, payload: &[u8]) -> Option<(Vec<u8>, u32)> {
        // Additional 5% for the data
        let buffer_size = (payload.len() as f64 * 1.05 + 1.0) as usize;
        let (compressed, type_flag) = match self.compression_type {
            COMPRESSION_FASTLZ => (fastlz::compress(payload), MEMC_VAL_COMPRESSION_FASTLZ),
            COMPRESSION_ZLIB => (zlib_compress(payload, self.compression_level.clamp(0, 9) as i32, buffer_size)?, MEMC_VAL_COMPRESSION_ZLIB),
            _ => return None,
        };
        if compressed.is_empty() {
            return None;
        }
        // This means the value was too small to be compressed and ended up larger
        if (payload.len() as f64) <= compressed.len() as f64 * self.compression_factor {
            return None;
        }
        let mut p = (payload.len() as u32).to_le_bytes().to_vec();
        p.extend_from_slice(&compressed);
        Some((p, type_flag))
    }

    /// s_memcached_result_to_zval(): None where it fails
    fn result_to_value(payload: &[u8], flags: u32) -> Option<Value> {
        let data = if memc_val_has_flag(flags, MEMC_VAL_COMPRESSED) { decompress_value(payload, flags)? } else { payload.to_vec() };
        Some(match flags & MEMC_MASK_TYPE {
            MEMC_VAL_IS_STRING => Value::Str(data),
            MEMC_VAL_IS_LONG => Value::Long(strtol(&data)),
            MEMC_VAL_IS_DOUBLE => Value::Double(match data.as_slice() {
                b"Infinity" => f64::INFINITY,
                b"-Infinity" => f64::NEG_INFINITY,
                b"NaN" => f64::NAN,
                d => strtod(d),
            }),
            MEMC_VAL_IS_BOOL => Value::Bool(!payload.is_empty() && data.first() == Some(&b'1')),
            t @ 4..=7 => Value::Serialized(t, data),
            _ => return None,
        })
    }

    /// the wire key (with OPT_PREFIX_KEY)
    fn wire_key(&self, key: &str) -> Vec<u8> {
        let mut k = self.prefix_key.as_bytes().to_vec();
        k.extend_from_slice(key.as_bytes());
        k
    }

    /// MEMC_CHECK_KEY: the result code BAD_KEY_PROVIDED for an invalid key
    fn check_key(&mut self, key: &str) -> bool {
        if !self.valid_key(key) {
            self.result_code = MEMCACHED_BAD_KEY_PROVIDED;
            return false;
        }
        true
    }

    /// get($key)
    pub fn get(&mut self, key: &str) -> Option<Value> {
        self.get_extended(key).map(|e| e.value)
    }

    /// get($key, null, Memcached::GET_EXTENDED): the value with its CAS token and user flags
    pub fn get_extended(&mut self, key: &str) -> Option<Extended> {
        self.get_impl(None, key)
    }

    /// getByKey($server_key, $key)
    pub fn get_by_key(&mut self, server_key: &str, key: &str) -> Option<Value> {
        self.get_impl(Some(server_key), key).map(|e| e.value)
    }

    /// getByKey($server_key, $key, null, Memcached::GET_EXTENDED)
    pub fn get_by_key_extended(&mut self, server_key: &str, key: &str) -> Option<Extended> {
        self.get_impl(Some(server_key), key)
    }

    /// php_memc_get_impl()
    fn get_impl(&mut self, server_key: Option<&str>, key: &str) -> Option<Extended> {
        self.result_code = MEMCACHED_SUCCESS;
        if !self.check_key(key) {
            return None;
        }
        let r = self.mget(server_key, &[key.to_string()], true);
        let found = r.and_then(|mut v| v.pop().map(|(_, v)| v));
        if found.is_none() && self.result_code == MEMCACHED_SUCCESS {
            self.result_code = MEMCACHED_NOTFOUND;
        }
        found
    }

    /// getMulti($keys): the items found (None: false), in the order the servers send them
    pub fn get_multi(&mut self, keys: &[String]) -> Option<Vec<(String, Value)>> {
        self.get_multi_impl(None, keys).map(|items| items.into_iter().map(|(k, e)| (k, e.value)).collect())
    }

    /// getMulti($keys, Memcached::GET_EXTENDED)
    pub fn get_multi_extended(&mut self, keys: &[String]) -> Option<Vec<(String, Extended)>> {
        self.get_multi_impl(None, keys)
    }

    /// getMultiByKey($server_key, $keys)
    pub fn get_multi_by_key(&mut self, server_key: &str, keys: &[String]) -> Option<Vec<(String, Value)>> {
        self.get_multi_impl(Some(server_key), keys).map(|items| items.into_iter().map(|(k, e)| (k, e.value)).collect())
    }

    /// getMultiByKey($server_key, $keys, Memcached::GET_EXTENDED)
    pub fn get_multi_by_key_extended(&mut self, server_key: &str, keys: &[String]) -> Option<Vec<(String, Extended)>> {
        self.get_multi_impl(Some(server_key), keys)
    }

    /// php_memc_getMulti_impl(): no keys is an empty array (NOTFOUND)
    fn get_multi_impl(&mut self, server_key: Option<&str>, keys: &[String]) -> Option<Vec<(String, Extended)>> {
        if keys.is_empty() {
            self.result_code = MEMCACHED_NOTFOUND;
            return Some(vec![]);
        }
        self.result_code = MEMCACHED_SUCCESS;
        self.mget(server_key, keys, false)
    }

    /// php_memc_mget_apply() over memcached_mget(_by_key)(): the items of the keys of a valid length,
    /// by server (all on the server of the server key), "gets" in the text protocol for the CAS
    /// tokens
    fn mget(&mut self, server_key: Option<&str>, keys: &[String], with_cas: bool) -> Option<Vec<(String, Extended)>> {
        // s_hash_to_keys(): only the length is checked
        let keys: Vec<&String> = keys.iter().filter(|k| !k.is_empty() && k.len() < 251).collect();
        if keys.is_empty() {
            self.result_code = MEMCACHED_BAD_KEY_PROVIDED;
            return None;
        }
        if self.servers.is_empty() {
            self.result_code = MEMCACHED_NO_SERVERS;
            return None;
        }
        // memcached_key_test() of every key
        if !keys.iter().all(|k| self.key_test(k.as_bytes())) {
            self.result_code = MEMCACHED_BAD_KEY_PROVIDED;
            return None;
        }
        // keys by server, in order of their first key
        let mut by_server: Vec<(usize, Vec<&String>)> = vec![];
        let master = server_key.map(|g| self.server_index(g.as_bytes()));
        for key in keys {
            let i = master.unwrap_or_else(|| self.server_index(key.as_bytes()));
            match by_server.iter_mut().find(|(s, _)| *s == i) {
                Some((_, ks)) => ks.push(key),
                None => by_server.push((i, vec![key])),
            }
        }
        // the replies are taken by server (memcached_io_get_readable_server(): the first server in
        // order that has data)
        by_server.sort_by_key(|(i, _)| *i);
        let gets = with_cas || self.behavior(OPT_SUPPORT_CAS) != 0;
        let mut out = vec![];
        let mut rc = MEMCACHED_SUCCESS;
        for (index, ks) in by_server {
            let wire: Vec<Vec<u8>> = ks.iter().map(|k| self.wire_key(k)).collect();
            let binary = self.binary();
            let prefix_len = self.prefix_key.len();
            let res = self.conn(index).and_then(|c| if binary { bin_mget(c, &wire) } else { text_mget(c, &wire, gets) });
            match res {
                Ok(items) => {
                    for (k, flags, payload, cas) in items {
                        let key = String::from_utf8_lossy(&k[prefix_len.min(k.len())..]).into_owned();
                        if let Some(value) = Self::result_to_value(&payload, flags) {
                            out.push((key, Extended { value, cas, flags: (flags & MEMC_MASK_USER) >> 16 }));
                        }
                    }
                }
                Err(e) => rc = self.fail(index, e),
            }
        }
        if rc != MEMCACHED_SUCCESS {
            self.result_code = rc;
            return None;
        }
        if out.is_empty() {
            self.result_code = MEMCACHED_NOTFOUND;
        }
        Some(out)
    }

    /// memcached_key_test(): a length of 1 to 250, and with MEMCACHED_BEHAVIOR_VERIFY_KEY over the
    /// text protocol only printable characters
    fn key_test(&self, key: &[u8]) -> bool {
        !key.is_empty() && key.len() < 251 && (self.binary() || self.behavior(OPT_VERIFY_KEY) == 0 || key.iter().all(u8::is_ascii_graphic))
    }

    /// setMulti($items, $expiration) of string values
    pub fn set_multi(&mut self, items: &[(String, Vec<u8>)], expiration: i64) -> bool {
        let items: Vec<(String, Zval)> = items.iter().map(|(k, v)| (k.clone(), Zval::Str(v))).collect();
        self.set_multi_values(&items, expiration)
    }

    /// setMulti($items, $expiration): every item is written (no key check but libmemcached's); the
    /// result is the last item's
    pub fn set_multi_values(&mut self, items: &[(String, Zval)], expiration: i64) -> bool {
        self.set_multi_impl(None, items, expiration)
    }

    /// setMultiByKey($server_key, $items, $expiration)
    pub fn set_multi_by_key(&mut self, server_key: &str, items: &[(String, Zval)], expiration: i64) -> bool {
        self.set_multi_impl(Some(server_key), items, expiration)
    }

    fn set_multi_impl(&mut self, server_key: Option<&str>, items: &[(String, Zval)], expiration: i64) -> bool {
        self.result_code = MEMCACHED_SUCCESS;
        for (key, value) in items {
            self.write(server_key, StoreOp::Set, key, Some(*value), expiration);
        }
        !is_error(self.result_code)
    }

    /// set($key, $value, $expiration) of a string value
    pub fn set(&mut self, key: &str, value: &[u8], expiration: i64) -> bool {
        self.set_value(key, Zval::Str(value), expiration)
    }

    /// set($key, $value, $expiration)
    pub fn set_value(&mut self, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Set, key, Some(value), expiration).unwrap_or(false)
    }

    /// setByKey($server_key, $key, $value, $expiration)
    pub fn set_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(Some(server_key), StoreOp::Set, key, Some(value), expiration).unwrap_or(false)
    }

    /// add($key, $value, $expiration)
    pub fn add(&mut self, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Add, key, Some(value), expiration).unwrap_or(false)
    }

    /// addByKey($server_key, $key, $value, $expiration)
    pub fn add_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(Some(server_key), StoreOp::Add, key, Some(value), expiration).unwrap_or(false)
    }

    /// replace($key, $value, $expiration)
    pub fn replace(&mut self, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Replace, key, Some(value), expiration).unwrap_or(false)
    }

    /// replaceByKey($server_key, $key, $value, $expiration)
    pub fn replace_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(Some(server_key), StoreOp::Replace, key, Some(value), expiration).unwrap_or(false)
    }

    /// append($key, $value): None is null (with compression on)
    pub fn append(&mut self, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(None, StoreOp::Append, key, Some(Zval::Str(value)), 0)
    }

    /// appendByKey($server_key, $key, $value)
    pub fn append_by_key(&mut self, server_key: &str, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(Some(server_key), StoreOp::Append, key, Some(Zval::Str(value)), 0)
    }

    /// prepend($key, $value): None is null (with compression on)
    pub fn prepend(&mut self, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(None, StoreOp::Prepend, key, Some(Zval::Str(value)), 0)
    }

    /// prependByKey($server_key, $key, $value)
    pub fn prepend_by_key(&mut self, server_key: &str, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(Some(server_key), StoreOp::Prepend, key, Some(Zval::Str(value)), 0)
    }

    /// touch($key, $expiration)
    pub fn touch(&mut self, key: &str, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Touch, key, None, expiration).unwrap_or(false)
    }

    /// touchByKey($server_key, $key, $expiration)
    pub fn touch_by_key(&mut self, server_key: &str, key: &str, expiration: i64) -> bool {
        self.store_impl(Some(server_key), StoreOp::Touch, key, None, expiration).unwrap_or(false)
    }

    /// php_memc_store_impl(): None is null (append/prepend with compression on)
    fn store_impl(&mut self, server_key: Option<&str>, op: StoreOp, key: &str, value: Option<Zval>, expiration: i64) -> Option<bool> {
        self.result_code = MEMCACHED_SUCCESS;
        if !self.check_key(key) {
            return Some(false);
        }
        // E_WARNING "cannot append/prepend with compression turned on"
        if self.compression && matches!(op, StoreOp::Append | StoreOp::Prepend) {
            return None;
        }
        Some(self.write(server_key, op, key, value, expiration))
    }

    /// cas($cas_token, $key, $value, $expiration) (the token as s_zval_to_uint64() reads it)
    pub fn cas(&mut self, cas_token: u64, key: &str, value: Zval, expiration: i64) -> bool {
        self.cas_impl(None, cas_token, key, value, expiration)
    }

    /// casByKey($cas_token, $server_key, $key, $value, $expiration)
    pub fn cas_by_key(&mut self, cas_token: u64, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool {
        self.cas_impl(Some(server_key), cas_token, key, value, expiration)
    }

    /// php_memc_cas_impl(): no retries
    fn cas_impl(&mut self, server_key: Option<&str>, cas_token: u64, key: &str, value: Zval, expiration: i64) -> bool {
        self.result_code = MEMCACHED_SUCCESS;
        if !self.check_key(key) {
            return false;
        }
        let Some(payload) = self.zval_to_payload(value) else {
            self.result_code = RES_PAYLOAD_FAILURE;
            return false;
        };
        if self.item_size_limit != 0 && payload.0.len() as i64 > self.item_size_limit {
            self.result_code = MEMCACHED_E2BIG;
            return false;
        }
        let rc = self.store(server_key, StoreOp::Cas(cas_token), key, Some(&payload), expiration);
        self.result_code = rc;
        !is_error(rc)
    }

    /// s_memc_write_zval(): the payload, then the store with the retries (a retry of a write by
    /// server key goes by the key itself, as the C does); the result code is the store's
    fn write(&mut self, server_key: Option<&str>, op: StoreOp, key: &str, value: Option<Zval>, expiration: i64) -> bool {
        let payload = match value {
            Some(v) => {
                let Some(p) = self.zval_to_payload(v) else {
                    self.result_code = RES_PAYLOAD_FAILURE;
                    return false;
                };
                // s_is_payload_too_big()
                if self.item_size_limit != 0 && p.0.len() as i64 > self.item_size_limit {
                    self.result_code = MEMCACHED_E2BIG;
                    return false;
                }
                Some(p)
            }
            None => None,
        };
        let mut retries = self.store_retry_count;
        let mut rc = self.store(server_key, op, key, payload.as_ref(), expiration);
        // s_should_retry_write()
        while is_error(rc) && !self.servers.is_empty() && retries > 0 {
            retries -= 1;
            rc = self.store(None, op, key, payload.as_ref(), expiration);
        }
        self.result_code = rc;
        !is_error(rc)
    }

    /// memcached_send() (set/add/replace/append/prepend/cas, by server key) and memcached_touch()
    fn store(&mut self, server_key: Option<&str>, op: StoreOp, key: &str, payload: Option<&(Vec<u8>, u32)>, expiration: i64) -> i32 {
        if self.servers.is_empty() {
            return MEMCACHED_NO_SERVERS;
        }
        if !self.key_test(key.as_bytes()) {
            return MEMCACHED_BAD_KEY_PROVIDED;
        }
        let index = self.server_index(server_key.unwrap_or(key).as_bytes());
        let wire = self.wire_key(key);
        let binary = self.binary();
        let res = self.conn(index).and_then(|c| match (payload, binary) {
            (Some((value, flags)), true) => bin_store(c, op, &wire, value, *flags, expiration as u32),
            (Some((value, flags)), false) => text_store(c, op, &wire, value, *flags, expiration),
            (None, true) => bin_simple(c, 0x1c, &wire, &(expiration as u32).to_be_bytes()),
            (None, false) => text_simple(c, &[b"touch ".as_slice(), &wire, format!(" {expiration}").as_bytes()].concat()),
        });
        match res {
            Ok(rc) => rc,
            Err(e) => self.fail(index, e),
        }
    }

    /// increment($key, $offset, $initial_value, $expiry): None is false; `initial` None leaves the
    /// arguments out (the item isn't created)
    pub fn increment(&mut self, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64> {
        self.incr_decr(None, key, offset, initial, expiry, true)
    }

    /// decrement($key, $offset, $initial_value, $expiry)
    pub fn decrement(&mut self, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64> {
        self.incr_decr(None, key, offset, initial, expiry, false)
    }

    /// incrementByKey($server_key, $key, $offset, $initial_value, $expiry)
    pub fn increment_by_key(&mut self, server_key: &str, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64> {
        self.incr_decr(Some(server_key), key, offset, initial, expiry, true)
    }

    /// decrementByKey($server_key, $key, $offset, $initial_value, $expiry)
    pub fn decrement_by_key(&mut self, server_key: &str, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64> {
        self.incr_decr(Some(server_key), key, offset, initial, expiry, false)
    }

    /// php_memc_incdec_impl()
    fn incr_decr(&mut self, server_key: Option<&str>, key: &str, offset: i64, initial: Option<i64>, expiry: i64, incr: bool) -> Option<i64> {
        self.result_code = MEMCACHED_SUCCESS;
        if !self.check_key(key) {
            return None;
        }
        // E_WARNING "offset cannot be a negative value"
        if offset < 0 {
            return None;
        }
        let (rc, value) = match initial {
            None => self.auto(server_key, key, offset as u64, None, incr),
            Some(initial) => {
                let mut retries = self.store_retry_count;
                loop {
                    // E_WARNING "Initial value is only supported with binary protocol"
                    if !self.binary() {
                        return None;
                    }
                    let (rc, value) = self.auto(server_key, key, offset as u64, Some((initial as u64, expiry as u32)), incr);
                    if is_error(rc) && !self.servers.is_empty() && retries > 0 {
                        retries -= 1;
                        continue;
                    }
                    break (rc, value);
                }
            }
        };
        self.result_code = rc;
        if is_error(rc) || value == u64::MAX {
            return None;
        }
        Some(value as i64)
    }

    /// increment_decrement_by_key() / _with_initial_by_key(): the result code and the value
    /// (UINT64_MAX without one)
    fn auto(&mut self, server_key: Option<&str>, key: &str, offset: u64, initial: Option<(u64, u32)>, incr: bool) -> (i32, u64) {
        if self.servers.is_empty() {
            return (MEMCACHED_NO_SERVERS, u64::MAX);
        }
        if !self.key_test(key.as_bytes()) {
            return (MEMCACHED_BAD_KEY_PROVIDED, u64::MAX);
        }
        let index = self.server_index(server_key.unwrap_or(key).as_bytes());
        let wire = self.wire_key(key);
        let binary = self.binary();
        let res = self.conn(index).and_then(|c| {
            if binary {
                // MEMCACHED_EXPIRATION_NOT_ADD without an initial value
                let (initial, expiration) = initial.unwrap_or((0, 0xffff_ffff));
                bin_incr_decr(c, if incr { 0x05 } else { 0x06 }, &wire, offset, initial, expiration)
            } else {
                text_incr_decr(c, incr, &wire, offset)
            }
        });
        match res {
            Ok(r) => r,
            Err(e) => (self.fail(index, e), u64::MAX),
        }
    }

    /// getStats($type): the stats of every server that answers, as "host:port" => [name => value]
    /// (None: false)
    pub fn get_stats(&mut self, args: Option<&str>) -> Option<Vec<(String, Vec<(String, StatValue)>)>> {
        let args = args.unwrap_or("");
        let mut out: Vec<(String, Vec<(String, StatValue)>)> = vec![];
        let binary = self.binary();
        for index in 0..self.servers.len() {
            let res = self.conn(index).and_then(|c| if binary { bin_stats(c, args.as_bytes()) } else { text_stats(c, args.as_bytes()) });
            match res {
                Ok(stats) => {
                    if stats.is_empty() {
                        continue;
                    }
                    let server = &self.servers[index];
                    let name = format!("{}:{}", server.host, server.port);
                    let values = stats.into_iter().map(|(k, v)| (k, stat_value(&v))).collect();
                    out.push((name, values));
                }
                Err(MEMCACHED_INVALID_ARGUMENTS) => {
                    self.result_code = MEMCACHED_INVALID_ARGUMENTS;
                    return None;
                }
                Err(e) => {
                    self.fail(index, e);
                }
            }
        }
        self.result_code = MEMCACHED_SUCCESS;
        Some(out)
    }

    /// deleteMulti($keys, $time): the result of every key that isn't empty (true or the result
    /// code), the last one is the result code
    pub fn delete_multi(&mut self, keys: &[String]) -> Vec<(String, DeleteResult)> {
        self.delete_multi_impl(None, keys, 0)
    }

    /// deleteMulti($keys, $time)
    pub fn delete_multi_time(&mut self, keys: &[String], time: i64) -> Vec<(String, DeleteResult)> {
        self.delete_multi_impl(None, keys, time)
    }

    /// deleteMultiByKey($server_key, $keys, $time)
    pub fn delete_multi_by_key(&mut self, server_key: &str, keys: &[String], time: i64) -> Vec<(String, DeleteResult)> {
        self.delete_multi_impl(Some(server_key), keys, time)
    }

    /// php_memc_deleteMulti_impl() (a key given twice keeps its first place and its last result)
    fn delete_multi_impl(&mut self, server_key: Option<&str>, keys: &[String], time: i64) -> Vec<(String, DeleteResult)> {
        self.result_code = MEMCACHED_SUCCESS;
        let mut out: Vec<(String, DeleteResult)> = vec![];
        for key in keys {
            if key.is_empty() {
                continue;
            }
            let rc = self.delete_one(server_key, key, time);
            self.result_code = rc;
            let r = if is_error(rc) { DeleteResult::Code(rc) } else { DeleteResult::True };
            match out.iter_mut().find(|(k, _)| k == key) {
                Some(e) => e.1 = r,
                None => out.push((key.clone(), r)),
            }
        }
        out
    }

    /// delete($key)
    pub fn delete(&mut self, key: &str) -> bool {
        self.delete_impl(None, key, 0)
    }

    /// delete($key, $time) (a time is refused by libmemcached: INVALID_ARGUMENTS)
    pub fn delete_time(&mut self, key: &str, time: i64) -> bool {
        self.delete_impl(None, key, time)
    }

    /// deleteByKey($server_key, $key, $time)
    pub fn delete_by_key(&mut self, server_key: &str, key: &str, time: i64) -> bool {
        self.delete_impl(Some(server_key), key, time)
    }

    /// php_memc_delete_impl()
    fn delete_impl(&mut self, server_key: Option<&str>, key: &str, time: i64) -> bool {
        self.result_code = MEMCACHED_SUCCESS;
        if !self.check_key(key) {
            return false;
        }
        self.result_code = self.delete_one(server_key, key, time);
        !is_error(self.result_code)
    }

    /// memcached_delete_by_key()
    fn delete_one(&mut self, server_key: Option<&str>, key: &str, time: i64) -> i32 {
        if self.servers.is_empty() {
            return MEMCACHED_NO_SERVERS;
        }
        if !self.key_test(key.as_bytes()) {
            return MEMCACHED_BAD_KEY_PROVIDED;
        }
        // "Memcached server version does not allow expiration of deleted items"
        if time != 0 {
            return MEMCACHED_INVALID_ARGUMENTS;
        }
        let index = self.server_index(server_key.unwrap_or(key).as_bytes());
        let wire = self.wire_key(key);
        let binary = self.binary();
        match self.conn(index).and_then(|c| if binary { bin_simple(c, 0x04, &wire, b"") } else { text_simple(c, &[b"delete ".as_slice(), &wire].concat()) }) {
            Ok(rc) => rc,
            Err(e) => self.fail(index, e),
        }
    }

    /// checkKey($key)
    pub fn check_key_valid(&mut self, key: &str) -> bool {
        self.result_code = MEMCACHED_SUCCESS;
        self.check_key(key)
    }

    /// getServerByKey($server_key): host, port and weight (always 0); None is false
    pub fn get_server_by_key(&mut self, server_key: &str) -> Option<(String, u16, u32)> {
        self.result_code = MEMCACHED_SUCCESS;
        if self.servers.is_empty() {
            self.result_code = MEMCACHED_NO_SERVERS;
            return None;
        }
        if !self.key_test(server_key.as_bytes()) {
            self.result_code = MEMCACHED_BAD_KEY_PROVIDED;
            return None;
        }
        let s = &self.servers[self.server_index(server_key.as_bytes())];
        Some((s.host.clone(), s.port, 0))
    }

    /// getVersion(): "host:port" => "major.minor.micro" of every server (255.255.255 where it
    /// isn't known); None is false (a server that fails: MEMCACHED_SOME_ERRORS)
    pub fn get_version(&mut self) -> Option<Vec<(String, String)>> {
        if self.servers.is_empty() {
            self.result_code = MEMCACHED_NO_SERVERS;
            return None;
        }
        let binary = self.binary();
        let mut errors = false;
        let mut out = vec![];
        for index in 0..self.servers.len() {
            let res = self.conn(index).and_then(|c| if binary { bin_version(c) } else { text_version(c) });
            let version = match res {
                Ok(Some(v)) => v,
                Ok(None) => {
                    errors = true;
                    (255, 255, 255)
                }
                Err(e) => {
                    self.fail(index, e);
                    errors = true;
                    (255, 255, 255)
                }
            };
            let s = &self.servers[index];
            out.push((format!("{}:{}", s.host, s.port), format!("{}.{}.{}", version.0, version.1, version.2)));
        }
        self.result_code = if errors { MEMCACHED_SOME_ERRORS } else { MEMCACHED_SUCCESS };
        if errors {
            return None;
        }
        Some(out)
    }

    /// quit(): the connections are closed
    pub fn quit(&mut self) -> bool {
        self.conns.clear();
        true
    }

    /// flush($delay): every server
    pub fn flush(&mut self, delay: u32) -> bool {
        self.result_code = MEMCACHED_SUCCESS;
        if self.servers.is_empty() {
            self.result_code = MEMCACHED_NO_SERVERS;
            return false;
        }
        let binary = self.binary();
        for index in 0..self.servers.len() {
            let res = self.conn(index).and_then(|c| {
                if binary {
                    bin_simple(c, 0x08, b"", &delay.to_be_bytes())
                } else if delay > 0 {
                    text_simple(c, format!("flush_all {delay}").as_bytes())
                } else {
                    text_simple(c, b"flush_all")
                }
            });
            let rc = match res {
                Ok(rc) => rc,
                Err(e) => self.fail(index, e),
            };
            if rc != MEMCACHED_SUCCESS {
                self.result_code = rc;
            }
        }
        self.result_code == MEMCACHED_SUCCESS
    }
}

/// s_long_value() / s_double_value(): a stat value as a long, else a double, else the string
fn stat_value(v: &[u8]) -> StatValue {
    let s = String::from_utf8_lossy(v).into_owned();
    let t = s.trim_start();
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
        if let Ok(l) = t.parse::<i64>() {
            return StatValue::Long(l);
        }
    }
    let plain = !t.is_empty() && !t.ends_with(['+', '-']) && !t.contains(['_']);
    match t.parse::<f64>() {
        Ok(d) if plain && d.is_finite() => StatValue::Double(d),
        Ok(d) if plain && ["inf", "infinity", "nan"].contains(&digits.to_ascii_lowercase().as_str()) => StatValue::Double(d),
        _ => StatValue::Str(s),
    }
}

/// php_memcached_g_fmt(): the shortest decimal that reads back as the double (zend_dtoa mode 0), in
/// the exponent form below 1e-4 and past 5 digits more than the precision
fn g_fmt(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    let mut b = String::new();
    if x.is_sign_negative() {
        b.push('-');
    }
    if x.is_infinite() {
        b.push_str("Infinity");
        return b;
    }
    // the digits and the decimal point position of the shortest representation
    let e = format!("{:e}", x.abs());
    let (mantissa, exp) = e.split_once('e').unwrap();
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let mut decpt = exp.parse::<i32>().unwrap() + 1;
    let nd = digits.len() as i32;
    if decpt <= -4 || decpt > nd + 5 {
        b.push_str(&digits[..1]);
        if nd > 1 {
            b.push('.');
            b.push_str(&digits[1..]);
        }
        b.push('e');
        decpt -= 1;
        if decpt < 0 {
            b.push('-');
            decpt = -decpt;
        } else {
            b.push('+');
        }
        // at least 2 digits
        b.push_str(&format!("{decpt:02}"));
    } else if decpt <= 0 {
        b.push('.');
        for _ in decpt..0 {
            b.push('0');
        }
        b.push_str(&digits);
    } else {
        for (i, c) in digits.chars().enumerate() {
            b.push(c);
            if i as i32 + 1 == decpt && (i as i32) + 1 < nd {
                b.push('.');
            }
        }
        for _ in nd..decpt {
            b.push('0');
        }
    }
    b
}

/// compress2() into a buffer of `capacity` bytes (None: Z_BUF_ERROR or another error)
fn zlib_compress(data: &[u8], level: i32, capacity: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; capacity.max(1)];
    let mut len = out.len() as libz_sys::uLongf;
    let status = unsafe { libz_sys::compress2(out.as_mut_ptr(), &mut len, data.as_ptr(), data.len() as libz_sys::uLong, level) };
    if status != libz_sys::Z_OK {
        return None;
    }
    out.truncate(len as usize);
    Some(out)
}

/// uncompress() into a buffer of the stored length (None: an error, also a larger value)
fn zlib_uncompress(data: &[u8], stored_length: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; stored_length.max(1)];
    let mut len = stored_length as libz_sys::uLongf;
    let status = unsafe { libz_sys::uncompress(out.as_mut_ptr(), &mut len, data.as_ptr(), data.len() as libz_sys::uLong) };
    if status != libz_sys::Z_OK {
        return None;
    }
    out.truncate(len as usize);
    Some(out)
}

/// s_decompress_value()
fn decompress_value(payload: &[u8], flags: u32) -> Option<Vec<u8>> {
    if payload.len() < 4 {
        return None;
    }
    let is_fastlz = memc_val_has_flag(flags, MEMC_VAL_COMPRESSION_FASTLZ);
    let is_zlib = memc_val_has_flag(flags, MEMC_VAL_COMPRESSION_ZLIB);
    // zstd support is not compiled in
    if memc_val_has_flag(flags, MEMC_VAL_COMPRESSION_ZSTD) || (!is_fastlz && !is_zlib) {
        return None;
    }
    let stored_length = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
    let data = &payload[4..];
    if is_fastlz {
        let mut out = fastlz::decompress(data, stored_length)?;
        // the string keeps its stored length
        out.resize(stored_length, 0);
        return Some(out);
    }
    zlib_uncompress(data, stored_length)
}

/// strtol($s, NULL, 10)
fn strtol(s: &[u8]) -> i64 {
    let s = std::str::from_utf8(s).unwrap_or("").trim_start();
    let (neg, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let mut v: i64 = 0;
    for c in digits.bytes().take_while(u8::is_ascii_digit) {
        v = match v.checked_mul(10).and_then(|v| if neg { v.checked_sub((c - b'0') as i64) } else { v.checked_add((c - b'0') as i64) }) {
            Some(v) => v,
            None => return if neg { i64::MIN } else { i64::MAX },
        };
    }
    v
}

/// zend_strtod($s, NULL)
fn strtod(s: &[u8]) -> f64 {
    let s = std::str::from_utf8(s).unwrap_or("").trim_start();
    let mut end = 0;
    for i in (1..=s.len()).rev() {
        if s.is_char_boundary(i) && s[..i].parse::<f64>().is_ok() && !s[..i].ends_with(['+', '-']) {
            end = i;
            break;
        }
    }
    s[..end].parse().unwrap_or(0.0)
}

/// hashkit_digest() with a memcached_hash_t
fn hashkit_digest(algorithm: i64, key: &[u8]) -> u32 {
    match algorithm {
        // MD5
        1 => {
            let d = Md5::digest(key);
            u32::from_le_bytes([d[0], d[1], d[2], d[3]])
        }
        // CRC
        2 => (crc32(key) >> 16) & 0x7fff,
        // FNV1_64
        3 => {
            let mut h: u64 = 0xcbf29ce484222325;
            for &b in key {
                h = h.wrapping_mul(0x100000001b3);
                h ^= b as u64;
            }
            h as u32
        }
        // FNV1A_64
        4 => {
            let mut h: u32 = 0x84222325;
            for &b in key {
                h ^= b as u32;
                h = (h as u64).wrapping_mul(0x100000001b3) as u32;
            }
            h
        }
        // FNV1_32
        5 => {
            let mut h: u32 = 2166136261;
            for &b in key {
                h = h.wrapping_mul(16777619);
                h ^= b as u32;
            }
            h
        }
        // FNV1A_32
        6 => {
            let mut h: u32 = 2166136261;
            for &b in key {
                h ^= b as u32;
                h = h.wrapping_mul(16777619);
            }
            h
        }
        // MURMUR
        8 => murmur(key),
        // DEFAULT: one at a time
        _ => {
            let mut value: u32 = 0;
            for &b in key {
                value = value.wrapping_add(b as i8 as i32 as u32);
                value = value.wrapping_add(value << 10);
                value ^= value >> 6;
            }
            value = value.wrapping_add(value << 3);
            value ^= value >> 11;
            value.wrapping_add(value << 15)
        }
    }
}

/// hashkit_crc32()
fn crc32(key: &[u8]) -> u32 {
    let mut crc: u32 = !0;
    for &b in key {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb88320 } else { crc >> 1 };
        }
    }
    !crc
}

/// hashkit_murmur() (MurmurHash2)
fn murmur(key: &[u8]) -> u32 {
    let m: u32 = 0x5bd1e995;
    let r = 24;
    let length = key.len() as u32;
    let seed = 0xdeadbeefu32.wrapping_mul(length);
    let mut h = seed ^ length;
    let mut chunks = key.chunks_exact(4);
    for c in &mut chunks {
        let mut k = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        k = k.wrapping_mul(m);
        k ^= k >> r;
        k = k.wrapping_mul(m);
        h = h.wrapping_mul(m);
        h ^= k;
    }
    let rest = chunks.remainder();
    if rest.len() >= 3 {
        h ^= (rest[2] as u32) << 16;
    }
    if rest.len() >= 2 {
        h ^= (rest[1] as u32) << 8;
    }
    if !rest.is_empty() {
        h ^= rest[0] as u32;
        h = h.wrapping_mul(m);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(m);
    h ^= h >> 15;
    h
}

// ---- the binary protocol ----

struct BinResponse {
    opcode: u8,
    status: u16,
    cas: u64,
    extras: Vec<u8>,
    key: Vec<u8>,
    value: Vec<u8>,
}

fn io_rc(e: std::io::Error) -> i32 {
    match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => MEMCACHED_TIMEOUT,
        std::io::ErrorKind::UnexpectedEof => MEMCACHED_UNKNOWN_READ_FAILURE,
        _ => MEMCACHED_READ_FAILURE,
    }
}

fn bin_packet(opcode: u8, key: &[u8], extras: &[u8], value: &[u8]) -> Vec<u8> {
    let mut p = vec![0x80, opcode];
    p.extend_from_slice(&(key.len() as u16).to_be_bytes());
    p.push(extras.len() as u8);
    p.push(0);
    p.extend_from_slice(&[0, 0]);
    p.extend_from_slice(&((extras.len() + key.len() + value.len()) as u32).to_be_bytes());
    p.extend_from_slice(&[0; 12]);
    p.extend_from_slice(extras);
    p.extend_from_slice(key);
    p.extend_from_slice(value);
    p
}

fn bin_send(s: &mut Stream, opcode: u8, key: &[u8], extras: &[u8], value: &[u8]) -> Result<(), i32> {
    s.write_all(&bin_packet(opcode, key, extras, value)).map_err(|_| MEMCACHED_WRITE_FAILURE)
}

fn bin_read(r: &mut BufReader<Stream>) -> Result<BinResponse, i32> {
    let mut h = [0u8; 24];
    r.read_exact(&mut h).map_err(io_rc)?;
    if h[0] != 0x81 {
        return Err(MEMCACHED_PROTOCOL_ERROR);
    }
    let klen = u16::from_be_bytes([h[2], h[3]]) as usize;
    let elen = h[4] as usize;
    let status = u16::from_be_bytes([h[6], h[7]]);
    let blen = u32::from_be_bytes([h[8], h[9], h[10], h[11]]) as usize;
    let cas = u64::from_be_bytes([h[16], h[17], h[18], h[19], h[20], h[21], h[22], h[23]]);
    let mut body = vec![0u8; blen];
    r.read_exact(&mut body).map_err(io_rc)?;
    if elen + klen > blen {
        return Err(MEMCACHED_PROTOCOL_ERROR);
    }
    let value = body.split_off(elen + klen);
    let key = body.split_off(elen);
    Ok(BinResponse { opcode: h[1], status, cas, extras: body, key, value })
}

/// a binary response status as a memcached_return_t (binary_read_one_response())
fn bin_status(status: u16) -> i32 {
    match status {
        0x00 => MEMCACHED_SUCCESS,
        0x01 => MEMCACHED_NOTFOUND,
        0x02 => MEMCACHED_DATA_EXISTS,
        0x03 => MEMCACHED_E2BIG,
        0x05 => MEMCACHED_NOTSTORED,
        0x20 => MEMCACHED_AUTH_FAILURE,
        0x21 => MEMCACHED_AUTH_CONTINUE,
        0x82 => MEMCACHED_MEMORY_ALLOCATION_FAILURE,
        // EINVAL, UNKNOWN_COMMAND, a non-numeric value of incr/decr …
        _ => MEMCACHED_UNKNOWN_READ_FAILURE,
    }
}

/// GETKQ for every key, then NOOP
fn bin_mget(r: &mut BufReader<Stream>, keys: &[Vec<u8>]) -> Result<Vec<(Vec<u8>, u32, Vec<u8>, u64)>, i32> {
    let mut req = vec![];
    for k in keys {
        req.extend_from_slice(&bin_packet(0x0d, k, b"", b""));
    }
    req.extend_from_slice(&bin_packet(0x0a, b"", b"", b""));
    r.get_mut().write_all(&req).map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    let mut out = vec![];
    loop {
        let res = bin_read(r)?;
        if res.opcode == 0x0a {
            return Ok(out);
        }
        if res.status == 0 && res.extras.len() >= 4 {
            let flags = u32::from_be_bytes([res.extras[0], res.extras[1], res.extras[2], res.extras[3]]);
            out.push((res.key, flags, res.value, res.cas));
        }
    }
}

/// memcached_send_binary(): SET/ADD/REPLACE (flags and expiration as extras), APPEND/PREPEND
/// (no extras); a CAS is a REPLACE with the token
fn bin_store(r: &mut BufReader<Stream>, op: StoreOp, key: &[u8], value: &[u8], flags: u32, expiration: u32) -> Result<i32, i32> {
    let (opcode, cas) = match op {
        StoreOp::Set => (0x01, 0),
        StoreOp::Add => (0x02, 0),
        StoreOp::Replace => (0x03, 0),
        StoreOp::Cas(cas) => (0x03, cas),
        StoreOp::Append => (0x0e, 0),
        StoreOp::Prepend => (0x0f, 0),
        StoreOp::Touch => unreachable!("touch has no value"),
    };
    let mut extras = vec![];
    if !matches!(op, StoreOp::Append | StoreOp::Prepend) {
        extras.extend_from_slice(&flags.to_be_bytes());
        extras.extend_from_slice(&expiration.to_be_bytes());
    }
    let mut packet = bin_packet(opcode, key, &extras, value);
    packet[16..24].copy_from_slice(&cas.to_be_bytes());
    r.get_mut().write_all(&packet).map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    Ok(bin_status(bin_read(r)?.status))
}

/// VERSION: (major, minor, micro), None where it doesn't parse
fn bin_version(r: &mut BufReader<Stream>) -> Result<Option<(u8, u8, u8)>, i32> {
    bin_send(r.get_mut(), 0x0b, b"", b"", b"")?;
    let res = bin_read(r)?;
    if bin_status(res.status) != MEMCACHED_SUCCESS {
        return Ok(None);
    }
    Ok(parse_version(&res.value))
}

/// "version": "VERSION x.y.z"
fn text_version(r: &mut BufReader<Stream>) -> Result<Option<(u8, u8, u8)>, i32> {
    r.get_mut().write_all(b"version\r\n").map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    let line = text_line(r)?;
    match line.strip_prefix(b"VERSION ") {
        Some(v) => Ok(parse_version(v)),
        None => Ok(None),
    }
}

/// the strtol()s of memcached_response(): major (not 0), '.', minor, '.', micro, each at most 255
fn parse_version(v: &[u8]) -> Option<(u8, u8, u8)> {
    // strtol(): leading spaces, a sign, the digits
    fn strtol(v: &[u8]) -> (i64, usize) {
        let mut i = 0;
        while i < v.len() && v[i].is_ascii_whitespace() {
            i += 1;
        }
        let neg = i < v.len() && v[i] == b'-';
        if i < v.len() && (v[i] == b'-' || v[i] == b'+') {
            i += 1;
        }
        let start = i;
        let mut n: i64 = 0;
        while i < v.len() && v[i].is_ascii_digit() {
            n = n.saturating_mul(10).saturating_add((v[i] - b'0') as i64);
            i += 1;
        }
        if i == start {
            return (0, 0);
        }
        (if neg { -n } else { n }, i)
    }
    let (major, mut end) = strtol(v);
    if major == 0 || !(0..=255).contains(&major) {
        return None;
    }
    end += 1;
    let (minor, e) = strtol(v.get(end..).unwrap_or_default());
    if !(0..=255).contains(&minor) {
        return None;
    }
    end += e + 1;
    let (micro, _) = strtol(v.get(end..).unwrap_or_default());
    if !(0..=255).contains(&micro) {
        return None;
    }
    Some((major as u8, minor as u8, micro as u8))
}

/// INCREMENT / DECREMENT: the result code and the new value (UINT64_MAX without one)
fn bin_incr_decr(r: &mut BufReader<Stream>, opcode: u8, key: &[u8], delta: u64, initial: u64, expiration: u32) -> Result<(i32, u64), i32> {
    let mut extras = delta.to_be_bytes().to_vec();
    extras.extend_from_slice(&initial.to_be_bytes());
    extras.extend_from_slice(&expiration.to_be_bytes());
    bin_send(r.get_mut(), opcode, key, &extras, b"")?;
    let res = bin_read(r)?;
    let rc = bin_status(res.status);
    if rc != MEMCACHED_SUCCESS {
        return Ok((rc, u64::MAX));
    }
    if res.value.len() != 8 {
        return Ok((MEMCACHED_UNKNOWN_READ_FAILURE, u64::MAX));
    }
    let mut v = [0u8; 8];
    v.copy_from_slice(&res.value);
    Ok((MEMCACHED_SUCCESS, u64::from_be_bytes(v)))
}

/// STAT: the key/value responses up to the empty one
fn bin_stats(r: &mut BufReader<Stream>, args: &[u8]) -> Result<Vec<(String, Vec<u8>)>, i32> {
    bin_send(r.get_mut(), 0x10, args, b"", b"")?;
    let mut out = vec![];
    loop {
        let res = bin_read(r)?;
        let rc = bin_status(res.status);
        if rc != MEMCACHED_SUCCESS {
            // the server's stats are left out
            return Ok(vec![]);
        }
        if res.key.is_empty() && res.value.is_empty() {
            return Ok(out);
        }
        // the C strings of the key and the value
        let key = res.key.split(|c| *c == 0).next().unwrap_or_default();
        let value = res.value.split(|c| *c == 0).next().unwrap_or_default();
        out.push((String::from_utf8_lossy(key).into_owned(), value.to_vec()));
    }
}

fn bin_simple(r: &mut BufReader<Stream>, opcode: u8, key: &[u8], extras: &[u8]) -> Result<i32, i32> {
    bin_send(r.get_mut(), opcode, key, extras, b"")?;
    Ok(bin_status(bin_read(r)?.status))
}

// ---- the text protocol ----

fn text_line(r: &mut BufReader<Stream>) -> Result<Vec<u8>, i32> {
    let mut line = vec![];
    let n = r.read_until(b'\n', &mut line).map_err(io_rc)?;
    if n == 0 {
        return Err(MEMCACHED_UNKNOWN_READ_FAILURE);
    }
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    Ok(line)
}

/// a text reply line as a memcached_return_t
fn text_status(line: &[u8]) -> i32 {
    match line {
        b"STORED" | b"DELETED" | b"OK" | b"TOUCHED" => MEMCACHED_SUCCESS,
        b"ERROR" => MEMCACHED_ERROR,
        b"NOT_FOUND" => MEMCACHED_NOTFOUND,
        b"NOT_STORED" => MEMCACHED_NOTSTORED,
        b"EXISTS" => MEMCACHED_DATA_EXISTS,
        b"SERVER_ERROR object too large for cache" => MEMCACHED_E2BIG,
        b"SERVER_ERROR out of memory storing object" => MEMCACHED_SERVER_MEMORY_ALLOCATION_FAILURE,
        l if l.starts_with(b"SERVER_ERROR") => MEMCACHED_SERVER_ERROR,
        l if l.starts_with(b"CLIENT_ERROR") => MEMCACHED_CLIENT_ERROR,
        _ => MEMCACHED_PROTOCOL_ERROR,
    }
}

fn text_mget(r: &mut BufReader<Stream>, keys: &[Vec<u8>], gets: bool) -> Result<Vec<(Vec<u8>, u32, Vec<u8>, u64)>, i32> {
    let mut req = if gets { b"gets".to_vec() } else { b"get".to_vec() };
    for k in keys {
        req.push(b' ');
        req.extend_from_slice(k);
    }
    req.extend_from_slice(b"\r\n");
    r.get_mut().write_all(&req).map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    let mut out = vec![];
    loop {
        let line = text_line(r)?;
        if line == b"END" {
            return Ok(out);
        }
        let parts: Vec<&[u8]> = line.split(|c| *c == b' ').collect();
        if parts.len() < 4 || parts[0] != b"VALUE" {
            return Err(MEMCACHED_PROTOCOL_ERROR);
        }
        let flags: u32 = std::str::from_utf8(parts[2]).ok().and_then(|s| s.parse().ok()).ok_or(MEMCACHED_PROTOCOL_ERROR)?;
        let len: usize = std::str::from_utf8(parts[3]).ok().and_then(|s| s.parse().ok()).ok_or(MEMCACHED_PROTOCOL_ERROR)?;
        let cas: u64 = parts.get(4).and_then(|c| std::str::from_utf8(c).ok()).and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut data = vec![0u8; len + 2];
        r.read_exact(&mut data).map_err(io_rc)?;
        data.truncate(len);
        out.push((parts[1].to_vec(), flags, data, cas));
    }
}

/// memcached_send_ascii(): "<verb> key flags exp len[ cas]" (a CAS token of 0 is left out: the
/// server then answers ERROR)
fn text_store(r: &mut BufReader<Stream>, op: StoreOp, key: &[u8], value: &[u8], flags: u32, expiration: i64) -> Result<i32, i32> {
    let verb: &[u8] = match op {
        StoreOp::Set => b"set ",
        StoreOp::Add => b"add ",
        StoreOp::Replace => b"replace ",
        StoreOp::Append => b"append ",
        StoreOp::Prepend => b"prepend ",
        StoreOp::Cas(_) => b"cas ",
        StoreOp::Touch => unreachable!("touch has no value"),
    };
    let mut req = verb.to_vec();
    req.extend_from_slice(key);
    req.extend_from_slice(format!(" {flags} {expiration} {}", value.len()).as_bytes());
    if let StoreOp::Cas(cas) = op {
        if cas != 0 {
            req.extend_from_slice(format!(" {cas}").as_bytes());
        }
    }
    req.extend_from_slice(b"\r\n");
    req.extend_from_slice(value);
    req.extend_from_slice(b"\r\n");
    r.get_mut().write_all(&req).map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    Ok(text_status(&text_line(r)?))
}

/// "incr" / "decr": the number, NOT_FOUND or an error
fn text_incr_decr(r: &mut BufReader<Stream>, incr: bool, key: &[u8], delta: u64) -> Result<(i32, u64), i32> {
    let mut req = if incr { b"incr ".to_vec() } else { b"decr ".to_vec() };
    req.extend_from_slice(key);
    req.extend_from_slice(format!(" {delta}\r\n").as_bytes());
    r.get_mut().write_all(&req).map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    let line = text_line(r)?;
    if line.first().is_some_and(u8::is_ascii_digit) {
        // strtoull()
        let digits: String = line.iter().take_while(|c| c.is_ascii_digit()).map(|c| *c as char).collect();
        return Ok(match digits.parse::<u64>() {
            Ok(v) => (MEMCACHED_SUCCESS, v),
            Err(_) => (MEMCACHED_UNKNOWN_READ_FAILURE, u64::MAX),
        });
    }
    Ok((text_status(&line), u64::MAX))
}

/// "stats <args>": the STAT lines up to END ("ERROR" is INVALID_ARGUMENTS)
fn text_stats(r: &mut BufReader<Stream>, args: &[u8]) -> Result<Vec<(String, Vec<u8>)>, i32> {
    r.get_mut().write_all(&[b"stats ".as_slice(), args, b"\r\n"].concat()).map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    let mut out = vec![];
    loop {
        let line = text_line(r)?;
        if let Some(rest) = line.strip_prefix(b"STAT ") {
            let key: Vec<u8> = rest.iter().take_while(|c| c.is_ascii_graphic()).copied().collect();
            let value: Vec<u8> = rest.get(key.len() + 1..).unwrap_or_default().iter().take_while(|c| !c.is_ascii_whitespace()).copied().collect();
            out.push((String::from_utf8_lossy(&key).into_owned(), value));
            continue;
        }
        return match text_status(&line) {
            _ if line == b"END" => Ok(out),
            MEMCACHED_ERROR => Err(MEMCACHED_INVALID_ARGUMENTS),
            // the server's stats are left out
            _ => Ok(vec![]),
        };
    }
}

fn text_simple(r: &mut BufReader<Stream>, command: &[u8]) -> Result<i32, i32> {
    r.get_mut().write_all(&[command, b"\r\n"].concat()).map_err(|_| MEMCACHED_WRITE_FAILURE)?;
    Ok(text_status(&text_line(r)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_ketama_continuum() {
        let mut m = Memcached::new(None);
        m.set_option(OPT_LIBKETAMA_COMPATIBLE, OptValue::Bool(true));
        m.add_servers(&[("10.0.0.1".into(), 11211, 0), ("10.0.0.2".into(), 11212, 0)]);
        assert_eq!(m.continuum.len(), 320);
        assert!(m.continuum.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(m.get_option(OPT_DISTRIBUTION), OptValue::Int(5));
        assert_eq!(m.get_option(OPT_HASH), OptValue::Int(1));
    }

    #[test]
    fn payload_flags() {
        let m = Memcached::new(None);
        assert_eq!(m.payload(b"abc"), (b"abc".to_vec(), 0));
        let big = b"abcdefgh".repeat(400);
        let (p, flags) = m.payload(&big);
        assert_eq!(flags, (MEMC_VAL_COMPRESSED | MEMC_VAL_COMPRESSION_FASTLZ) << 4);
        assert_eq!(Memcached::result_to_value(&p, flags), Some(Value::Str(big)));
        assert_eq!(Memcached::result_to_value(b"1.5", 2), Some(Value::Double(1.5)));
        assert_eq!(Memcached::result_to_value(b"", 3), Some(Value::Bool(false)));
    }

    #[test]
    fn no_server() {
        let mut m = Memcached::new(None);
        m.add_server("127.0.0.1", 1, 0);
        assert_eq!(m.get("x"), None);
        assert_eq!(m.get_result_code(), 3);
        assert!(!m.set_multi(&[("a".into(), b"b".to_vec())], 0));
        assert_eq!(m.get_result_message(), "SERVER HAS FAILED AND IS DISABLED UNTIL TIMED RETRY");
    }
}
