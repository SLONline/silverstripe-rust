//! `\Memcached` (php-memcached 3.4 on libmemcached-awesome 1.1): servers with libmemcached's server
//! selection, the binary and the text protocol, SASL PLAIN, the extension's value flags (strings,
//! longs, doubles, bools and serialized values), FastLZ and zlib compression, get/set/delete/flush,
//! increment/decrement, cas, touch and getStats, getDelayed/fetch/fetchAll, getAllKeys, the
//! encoding key, virtual buckets, and the result codes, messages and libmemcached's last error PHP
//! reports. The reference build has igbinary and JSON but neither msgpack nor zstd.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};

use crate::aes;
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

/// `\Memcached::OPT_COMPRESSION`.
pub const OPT_COMPRESSION: i64 = -1001;
/// `\Memcached::OPT_PREFIX_KEY`.
pub const OPT_PREFIX_KEY: i64 = -1002;
/// `\Memcached::OPT_SERIALIZER`.
pub const OPT_SERIALIZER: i64 = -1003;
/// `\Memcached::OPT_COMPRESSION_TYPE`.
pub const OPT_COMPRESSION_TYPE: i64 = -1004;
/// `\Memcached::OPT_STORE_RETRY_COUNT`.
pub const OPT_STORE_RETRY_COUNT: i64 = -1005;
/// `\Memcached::OPT_USER_FLAGS`.
pub const OPT_USER_FLAGS: i64 = -1006;
/// `\Memcached::OPT_COMPRESSION_LEVEL`.
pub const OPT_COMPRESSION_LEVEL: i64 = -1007;
/// `\Memcached::OPT_ITEM_SIZE_LIMIT`.
pub const OPT_ITEM_SIZE_LIMIT: i64 = -1008;
/// `\Memcached::OPT_NO_BLOCK`.
pub const OPT_NO_BLOCK: i64 = 0;
/// `\Memcached::OPT_TCP_NODELAY`.
pub const OPT_TCP_NODELAY: i64 = 1;
/// `\Memcached::OPT_HASH`.
pub const OPT_HASH: i64 = 2;
/// `\Memcached::OPT_POLL_TIMEOUT`.
pub const OPT_POLL_TIMEOUT: i64 = 8;
/// `\Memcached::OPT_DISTRIBUTION`.
pub const OPT_DISTRIBUTION: i64 = 9;
/// `\Memcached::OPT_SUPPORT_CAS`.
pub const OPT_SUPPORT_CAS: i64 = 7;
/// Memcached::OPT_VERIFY_KEY (MEMCACHED_BEHAVIOR_VERIFY_KEY)
pub const OPT_VERIFY_KEY: i64 = 13;
/// `\Memcached::OPT_SORT_HOSTS`.
pub const OPT_SORT_HOSTS: i64 = 12;
/// `\Memcached::OPT_CONNECT_TIMEOUT`.
pub const OPT_CONNECT_TIMEOUT: i64 = 14;
/// `\Memcached::OPT_RETRY_TIMEOUT`.
pub const OPT_RETRY_TIMEOUT: i64 = 15;
/// `\Memcached::OPT_LIBKETAMA_COMPATIBLE`.
pub const OPT_LIBKETAMA_COMPATIBLE: i64 = 16;
/// `\Memcached::OPT_LIBKETAMA_HASH`.
pub const OPT_LIBKETAMA_HASH: i64 = 17;
/// `\Memcached::OPT_BINARY_PROTOCOL`.
pub const OPT_BINARY_PROTOCOL: i64 = 18;
/// `\Memcached::OPT_SEND_TIMEOUT`.
pub const OPT_SEND_TIMEOUT: i64 = 19;
/// `\Memcached::OPT_RECV_TIMEOUT`.
pub const OPT_RECV_TIMEOUT: i64 = 20;
/// `\Memcached::OPT_HASH_WITH_PREFIX_KEY`.
pub const OPT_HASH_WITH_PREFIX_KEY: i64 = 25;
/// `\Memcached::SERIALIZER_PHP`.
pub const SERIALIZER_PHP: i64 = 1;
/// `\Memcached::SERIALIZER_IGBINARY`.
pub const SERIALIZER_IGBINARY: i64 = 2;
/// `\Memcached::SERIALIZER_JSON`.
pub const SERIALIZER_JSON: i64 = 3;
/// `\Memcached::SERIALIZER_JSON_ARRAY`.
pub const SERIALIZER_JSON_ARRAY: i64 = 4;
/// `\Memcached::GET_EXTENDED`.
pub const GET_EXTENDED: i64 = 2;
/// MEMC_RES_PAYLOAD_FAILURE
pub const RES_PAYLOAD_FAILURE: i32 = -1001;
/// `\Memcached::COMPRESSION_ZLIB`.
pub const COMPRESSION_ZLIB: i64 = 1;
/// `\Memcached::COMPRESSION_FASTLZ`.
pub const COMPRESSION_FASTLZ: i64 = 2;
/// `\Memcached::RES_SUCCESS`.
pub const RES_SUCCESS: i32 = 0;
/// `\Memcached::RES_NOTFOUND`.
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
const DISTRIBUTION_VIRTUAL_BUCKET: i64 = 6;

// memcached_return_t
const MEMCACHED_SUCCESS: i32 = 0;
const MEMCACHED_FAILURE: i32 = 1;
const MEMCACHED_END: i32 = 21;
const MEMCACHED_NOT_SUPPORTED: i32 = 28;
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
        4 => "CONNECTION BIND FAILURE",
        8 => "PROTOCOL ERROR",
        9 => "CLIENT ERROR",
        10 => "SERVER ERROR",
        11 => "ERROR was returned by server",
        12 => "CONNECTION DATA EXISTS",
        13 => "CONNECTION DATA DOES NOT EXIST",
        14 => "NOT STORED",
        15 => "STORED",
        16 => "NOT FOUND",
        17 => "MEMORY ALLOCATION FAILURE",
        18 => "PARTIAL READ",
        19 => "SOME ERRORS WERE REPORTED",
        20 => "NO SERVERS DEFINED",
        21 => "SERVER END",
        22 => "SERVER DELETE",
        23 => "SERVER VALUE",
        24 => "STAT VALUE",
        25 => "ITEM VALUE",
        26 => "SYSTEM ERROR",
        27 => "COULD NOT OPEN UNIX SOCKET",
        28 => "ACTION NOT SUPPORTED",
        29 => "A KEY LENGTH OF ZERO WAS PROVIDED",
        30 => "FETCH WAS NOT COMPLETED",
        31 => "A TIMEOUT OCCURRED",
        32 => "ACTION QUEUED",
        33 => "A BAD KEY WAS PROVIDED/CHARACTERS OUT OF RANGE",
        34 => "THE HOST TRANSPORT PROTOCOL DOES NOT MATCH THAT OF THE CLIENT",
        35 => "SERVER IS MARKED DEAD",
        36 => "ENCOUNTERED AN UNKNOWN STAT KEY",
        37 => "ITEM TOO BIG",
        38 => "INVALID ARGUMENTS",
        39 => "KEY RETURNED FROM SERVER WAS TOO LARGE",
        40 => "FAILED TO SEND AUTHENTICATION TO SERVER",
        41 => "AUTHENTICATION FAILURE",
        42 => "CONTINUE AUTHENTICATION",
        43 => "ERROR OCCURED WHILE PARSING",
        44 => "USER INITIATED ERROR OCCURED WHILE PARSING",
        45 => "DEPRECATED",
        46 => "OPERATION IN PROCESS",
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
    /// An int (or a value converted with `zval_get_long()`).
    Int(i64),
    /// A bool.
    Bool(bool),
    /// A string.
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
    /// A string (MEMC_VAL_IS_STRING).
    Str(Vec<u8>),
    /// An int (MEMC_VAL_IS_LONG).
    Long(i64),
    /// A float (MEMC_VAL_IS_DOUBLE).
    Double(f64),
    /// A bool (MEMC_VAL_IS_BOOL).
    Bool(bool),
    /// a serialized value (MEMC_VAL_IS_SERIALIZED, _IGBINARY, _JSON, _MSGPACK) with its type
    Serialized(u32, Vec<u8>),
}

/// a PHP value to store: the scalars the extension stores itself, anything else by the serializer
#[derive(Clone, Copy)]
pub enum Zval<'a> {
    /// A string, stored as it is.
    Str(&'a [u8]),
    /// An int, stored as its decimal string (never compressed).
    Long(i64),
    /// A float, stored as its shortest string (`%g`-like, never compressed).
    Double(f64),
    /// A bool, stored as `1` or an empty string.
    Bool(bool),
    /// Any other value, stored by the serializer.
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
    /// An integer statistic.
    Long(i64),
    /// A float statistic.
    Double(f64),
    /// Any other statistic, as its string.
    Str(String),
}

/// an item of get()/getMulti() with Memcached::GET_EXTENDED
#[derive(Clone, Debug, PartialEq)]
pub struct Extended {
    /// The value.
    pub value: Value,
    /// The CAS token.
    pub cas: u64,
    /// the user flags (OPT_USER_FLAGS of the writer)
    pub flags: u32,
}

/// a result of deleteMulti(): true, or the result code
#[derive(Clone, Debug, PartialEq)]
pub enum DeleteResult {
    /// The key was deleted.
    True,
    /// The result code of the failed delete.
    Code(i32),
}

/// an item of fetch()/fetchAll() and of the getDelayed() callback: PHP adds "cas" and "flags" to the
/// array only where the CAS token isn't 0
#[derive(Clone, Debug, PartialEq)]
pub struct FetchItem {
    /// The key.
    pub key: String,
    /// The value.
    pub value: Value,
    /// The CAS token (0 when there is none).
    pub cas: u64,
    /// the user flags (OPT_USER_FLAGS of the writer)
    pub flags: u32,
}

/// libmemcached's last error (memcached_last_error*()): the newest of the error list
#[derive(Clone, Debug, PartialEq)]
struct LastError {
    rc: i32,
    errno: i32,
    message: String,
}

/// where the reference libmemcached was built: its MEMCACHED_AT locations in the error messages
const SOURCE_DIR: &str = "/Users/mamp/Desktop/build-Ordner/libmemcached-1.1.4/src/libmemcached/";

const MEMCACHED_STORED: i32 = 15;
const MEMCACHED_PARTIAL_READ: i32 = 18;
const MEMCACHED_DELETED: i32 = 22;
const MEMCACHED_VALUE: i32 = 23;
const MEMCACHED_STAT: i32 = 24;
const MEMCACHED_ITEM: i32 = 25;
const MEMCACHED_ERRNO: i32 = 26;
const MEMCACHED_FETCH_NOTFINISHED: i32 = 30;
const MEMCACHED_BUFFERED: i32 = 32;
const MEMCACHED_IN_PROGRESS: i32 = 46;
const MEMCACHED_MAXIMUM_RETURN: i32 = 49;

/// the libmemcached behaviors without a `\Memcached::OPT_*` constant of their own here
const BEHAVIOR_NO_BLOCK: i64 = 0;
const BEHAVIOR_TCP_NODELAY: i64 = 1;
const BEHAVIOR_SOCKET_SEND_SIZE: i64 = 4;
const BEHAVIOR_SOCKET_RECV_SIZE: i64 = 5;
const BEHAVIOR_BUFFER_REQUESTS: i64 = 10;
const BEHAVIOR_BINARY_PROTOCOL: i64 = 18;
const BEHAVIOR_IO_MSG_WATERMARK: i64 = 22;
const BEHAVIOR_IO_BYTES_WATERMARK: i64 = 23;
const BEHAVIOR_IO_KEY_PREFETCH: i64 = 24;
const BEHAVIOR_NOREPLY: i64 = 26;
const BEHAVIOR_USE_UDP: i64 = 27;
const BEHAVIOR_TCP_KEEPALIVE: i64 = 32;
const BEHAVIOR_TCP_KEEPIDLE: i64 = 33;

/// MEMCACHED_MAX_BUFFER: the size of the read and of the write buffer of a server
const MAX_BUFFER: usize = 8196;
/// MEMCACHED_DEFAULT_COMMAND_SIZE
const DEFAULT_COMMAND_SIZE: usize = 350;
/// SMALL_STRING_LEN
const SMALL_STRING_LEN: usize = 1024;

/// memcached_success() of libmemcached-1.0/return.h
fn success(rc: i32) -> bool {
    matches!(rc, MEMCACHED_BUFFERED | MEMCACHED_DELETED | MEMCACHED_END | MEMCACHED_ITEM | MEMCACHED_STAT | MEMCACHED_STORED | MEMCACHED_SUCCESS | MEMCACHED_VALUE)
}

/// memcached_failed()
fn failed(rc: i32) -> bool {
    rc != MEMCACHED_AUTH_CONTINUE && !success(rc)
}

/// memcached_fatal()
fn fatal(rc: i32) -> bool {
    failed(rc)
        && !matches!(
            rc,
            MEMCACHED_CLIENT_ERROR | MEMCACHED_DATA_EXISTS | MEMCACHED_E2BIG | MEMCACHED_ERROR | MEMCACHED_NOTFOUND | MEMCACHED_NOTSTORED | MEMCACHED_SERVER_MEMORY_ALLOCATION_FAILURE
        )
}

/// s_memcached_return_is_error(status, strict = 0): SOME_ERRORS isn't an error either
fn is_error_loose(rc: i32) -> bool {
    rc != MEMCACHED_SOME_ERRORS && is_error(rc)
}

/// the instances of the persistent ids (new Memcached($persistent_id)): PHP keeps the whole
/// memcached_st of a persistent id (servers, options, connections and their state) for every
/// object of this process created with it
type Shared = Arc<Mutex<Memc>>;

fn persistent() -> &'static Mutex<HashMap<String, Shared>> {
    static P: OnceLock<Mutex<HashMap<String, Shared>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

enum Stream {
    Tcp(TcpStream),
    Unix(UnixStream),
}

impl Stream {
    fn fd(&self) -> RawFd {
        match self {
            Stream::Tcp(s) => s.as_raw_fd(),
            Stream::Unix(s) => s.as_raw_fd(),
        }
    }

    fn shutdown_write(&self) {
        let _ = match self {
            Stream::Tcp(s) => s.shutdown(Shutdown::Write),
            Stream::Unix(s) => s.shutdown(Shutdown::Write),
        };
    }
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

/// the socket of an instance with its read buffer (read_buffer_length bytes from read_ptr) and
/// its write buffer (write_buffer_offset bytes)
struct Conn {
    stream: Stream,
    rbuf: Vec<u8>,
    rpos: usize,
    rlen: usize,
    wbuf: Vec<u8>,
    /// options.is_shutting_down
    shutting_down: bool,
}

impl Conn {
    fn new(stream: Stream) -> Conn {
        Conn { stream, rbuf: vec![0; MAX_BUFFER], rpos: 0, rlen: 0, wbuf: Vec::with_capacity(MAX_BUFFER), shutting_down: false }
    }
}

/// A server of the server list (addServer()) with its instance state (memcached_instance_st).
struct Server {
    host: String,
    port: u16,
    weight: u32,
    next_retry: u64,
    /// the socket (fd), None is INVALID_SOCKET
    conn: Option<Conn>,
    /// cursor_active_: the replies the server owes
    cursor: u32,
    io_bytes_sent: u32,
    /// major, minor and micro version (UINT8_MAX where it isn't known)
    version: (u8, u8, u8),
}

/// memcached_result_st
#[derive(Clone, Debug)]
struct McResult {
    key: Vec<u8>,
    value: Vec<u8>,
    flags: u32,
    cas: u64,
    numeric: u64,
    /// the results memcached_fetch_result() returned into it
    count: u32,
}

impl McResult {
    fn new() -> McResult {
        McResult { key: vec![], value: vec![], flags: 0, cas: 0, numeric: u64::MAX, count: 0 }
    }

    /// memcached_result_reset()
    fn reset(&mut self) {
        self.key.clear();
        self.value.clear();
        self.flags = 0;
        self.cas = 0;
        self.numeric = u64::MAX;
    }
}

/// what one turn of php_memc_result_apply() gave
enum Step {
    Item(FetchItem),
    /// s_memcached_result_to_zval() failed: SOME_ERRORS, on with the next result
    Skip,
    /// memcached_fetch_result() returned nothing
    Done,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// \Memcached: the object (its result code and isPristine()) over the memcached_st, which the
/// objects of a persistent id share
pub struct Memcached {
    memc: Shared,
    result_code: i32,
    pristine: bool,
}

impl Default for Memcached {
    fn default() -> Self {
        Memcached::new(None)
    }
}

/// the methods that run on the memcached_st with the object's result code
macro_rules! delegate {
    ($( $(#[$m:meta])* fn $name:ident(&mut self $(, $a:ident: $t:ty)*) -> $r:ty; )*) => {
        $(
            $(#[$m])*
            pub fn $name(&mut self $(, $a: $t)*) -> $r {
                self.with(|m| m.$name($($a),*))
            }
        )*
    };
}

impl Memcached {
    /// new Memcached($persistent_id): the ini defaults of the reference install (memcached.serializer
    /// igbinary, compression_type fastlz, level 3, threshold 2000, factor 1.3); a persistent id
    /// seen before in this process shares the memcached_st it was left with (servers, options,
    /// connections, the last error and the results not fetched yet), and isPristine() is false; an
    /// empty id isn't persistent
    pub fn new(persistent_id: Option<&str>) -> Memcached {
        match persistent_id.filter(|id| !id.is_empty()) {
            Some(id) => {
                let mut registry = persistent().lock().unwrap_or_else(|e| e.into_inner());
                if let Some(m) = registry.get(id) {
                    return Memcached { memc: m.clone(), result_code: MEMCACHED_SUCCESS, pristine: false };
                }
                let m = Arc::new(Mutex::new(Memc::new(Some(id))));
                registry.insert(id.to_string(), m.clone());
                Memcached { memc: m, result_code: MEMCACHED_SUCCESS, pristine: true }
            }
            None => Memcached { memc: Arc::new(Mutex::new(Memc::new(None))), result_code: MEMCACHED_SUCCESS, pristine: true },
        }
    }

    fn lock(&self) -> MutexGuard<'_, Memc> {
        self.memc.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// a call on the memcached_st with this object's result code (intern->rescode)
    fn with<R>(&mut self, f: impl FnOnce(&mut Memc) -> R) -> R {
        let memc = self.memc.clone();
        let mut m = memc.lock().unwrap_or_else(|e| e.into_inner());
        m.result_code = self.result_code;
        let r = f(&mut m);
        self.result_code = m.result_code;
        r
    }

    /// isPersistent()
    pub fn is_persistent(&self) -> bool {
        self.lock().persistent_id.is_some()
    }

    /// isPristine(): false for a persistent id an earlier object of this process had
    pub fn is_pristine(&self) -> bool {
        self.pristine
    }

    /// getResultCode()
    pub fn get_result_code(&self) -> i32 {
        self.result_code
    }

    /// getResultMessage()
    pub fn get_result_message(&self) -> String {
        strerror(self.result_code).to_string()
    }

    /// getLastErrorCode(): memcached_last_error()
    pub fn get_last_error_code(&self) -> i32 {
        self.lock().get_last_error_code()
    }

    /// getLastErrorMessage(): memcached_last_error_message() (`(<memcached_st address>) <message>
    /// -> <source>:<line>` as libmemcached formats it)
    pub fn get_last_error_message(&self) -> String {
        self.lock().get_last_error_message()
    }

    /// getLastErrorErrno(): memcached_last_error_errno()
    pub fn get_last_error_errno(&self) -> i32 {
        self.lock().get_last_error_errno()
    }

    /// getLastDisconnectedServer(): host and port of the last server that failed (None is false)
    pub fn get_last_disconnected_server(&self) -> Option<(String, u16)> {
        self.lock().last_disconnected.clone()
    }

    /// getOption($option)
    pub fn get_option(&self, option: i64) -> OptValue {
        self.lock().get_option(option)
    }

    /// getServerList()
    pub fn get_server_list(&self) -> Vec<(String, u16, u32)> {
        self.lock().get_server_list()
    }

    /// the server index of a key (for the comparisons with PHP)
    #[doc(hidden)]
    pub fn debug_server_index(&self, key: &str) -> usize {
        self.lock().server_index(key.as_bytes())
    }

    /// the payload and flags of a string value (for the comparisons with PHP)
    #[doc(hidden)]
    pub fn debug_payload(&self, value: &[u8]) -> (Vec<u8>, u32) {
        self.lock().payload(value)
    }

    delegate! {
        /// flushBuffers(): memcached_flush_buffers(), the buffered requests (OPT_BUFFER_WRITES) sent
        fn flush_buffers(&mut self) -> bool;
        /// setOption($option, $value) (php_memc_set_option(): only a failure, the libmemcached
        /// behaviors and KETAMA_WEIGHTED touch the result code)
        fn set_option(&mut self, option: i64, value: OptValue) -> bool;
        /// setOptions($options): false when one of them fails
        fn set_options(&mut self, options: &[(i64, OptValue)]) -> bool;
        /// addServer($host, $port, $weight)
        fn add_server(&mut self, host: &str, port: u16, weight: u32) -> bool;
        /// addServers($servers) (memcached_server_add_with_weight / _unix_socket_with_weight)
        fn add_servers(&mut self, servers: &[(String, u16, u32)]) -> bool;
        /// resetServerList() (memcached_servers_reset(): every connection quits)
        fn reset_server_list(&mut self) -> bool;
        /// setSaslAuthData($username, $password): only over the binary protocol
        fn set_sasl_auth_data(&mut self, username: &str, password: &str) -> bool;
        /// setEncodingKey($key): the values are encrypted with AES (hashkit_key())
        fn set_encoding_key(&mut self, key: &[u8]) -> bool;
        /// setBucket($host_map, $forward_map, $replicas): the virtual buckets
        fn set_bucket(&mut self, host_map: &[i64], forward_map: Option<&[i64]>, replicas: i64) -> bool;
        /// get($key)
        fn get(&mut self, key: &str) -> Option<Value>;
        /// get($key, null, Memcached::GET_EXTENDED): the value with its CAS token and user flags
        fn get_extended(&mut self, key: &str) -> Option<Extended>;
        /// getByKey($server_key, $key)
        fn get_by_key(&mut self, server_key: &str, key: &str) -> Option<Value>;
        /// getByKey($server_key, $key, null, Memcached::GET_EXTENDED)
        fn get_by_key_extended(&mut self, server_key: &str, key: &str) -> Option<Extended>;
        /// getMulti($keys): the items found (None: false), in the order the servers send them
        fn get_multi(&mut self, keys: &[String]) -> Option<Vec<(String, Value)>>;
        /// getMulti($keys, Memcached::GET_EXTENDED)
        fn get_multi_extended(&mut self, keys: &[String]) -> Option<Vec<(String, Extended)>>;
        /// getMultiByKey($server_key, $keys)
        fn get_multi_by_key(&mut self, server_key: &str, keys: &[String]) -> Option<Vec<(String, Value)>>;
        /// getMultiByKey($server_key, $keys, Memcached::GET_EXTENDED)
        fn get_multi_by_key_extended(&mut self, server_key: &str, keys: &[String]) -> Option<Vec<(String, Extended)>>;
        /// getDelayed($keys, $with_cas): the request is sent, fetch()/fetchAll() take the results
        fn get_delayed(&mut self, keys: &[String], with_cas: bool) -> bool;
        /// getDelayedByKey($server_key, $keys, $with_cas)
        fn get_delayed_by_key(&mut self, server_key: &str, keys: &[String], with_cas: bool) -> bool;
        /// fetch(): the next result of getDelayed() (None: false, NOTFOUND at the end)
        fn fetch(&mut self) -> Option<FetchItem>;
        /// fetchAll(): the results of getDelayed() left (None: false; nothing left is NOTFOUND)
        fn fetch_all(&mut self) -> Option<Vec<FetchItem>>;
        /// setMulti($items, $expiration) of string values
        fn set_multi(&mut self, items: &[(String, Vec<u8>)], expiration: i64) -> bool;
        /// setMulti($items, $expiration): every item is written; the result is the last item's
        fn set_multi_values(&mut self, items: &[(String, Zval)], expiration: i64) -> bool;
        /// setMultiByKey($server_key, $items, $expiration)
        fn set_multi_by_key(&mut self, server_key: &str, items: &[(String, Zval)], expiration: i64) -> bool;
        /// set($key, $value, $expiration) of a string value
        fn set(&mut self, key: &str, value: &[u8], expiration: i64) -> bool;
        /// set($key, $value, $expiration)
        fn set_value(&mut self, key: &str, value: Zval, expiration: i64) -> bool;
        /// setByKey($server_key, $key, $value, $expiration)
        fn set_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool;
        /// add($key, $value, $expiration)
        fn add(&mut self, key: &str, value: Zval, expiration: i64) -> bool;
        /// addByKey($server_key, $key, $value, $expiration)
        fn add_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool;
        /// replace($key, $value, $expiration)
        fn replace(&mut self, key: &str, value: Zval, expiration: i64) -> bool;
        /// replaceByKey($server_key, $key, $value, $expiration)
        fn replace_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool;
        /// append($key, $value): None is null (with compression on)
        fn append(&mut self, key: &str, value: &[u8]) -> Option<bool>;
        /// appendByKey($server_key, $key, $value)
        fn append_by_key(&mut self, server_key: &str, key: &str, value: &[u8]) -> Option<bool>;
        /// prepend($key, $value): None is null (with compression on)
        fn prepend(&mut self, key: &str, value: &[u8]) -> Option<bool>;
        /// prependByKey($server_key, $key, $value)
        fn prepend_by_key(&mut self, server_key: &str, key: &str, value: &[u8]) -> Option<bool>;
        /// touch($key, $expiration)
        fn touch(&mut self, key: &str, expiration: i64) -> bool;
        /// touchByKey($server_key, $key, $expiration)
        fn touch_by_key(&mut self, server_key: &str, key: &str, expiration: i64) -> bool;
        /// cas($cas_token, $key, $value, $expiration) (the token as s_zval_to_uint64() reads it)
        fn cas(&mut self, cas_token: u64, key: &str, value: Zval, expiration: i64) -> bool;
        /// casByKey($cas_token, $server_key, $key, $value, $expiration)
        fn cas_by_key(&mut self, cas_token: u64, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool;
        /// increment($key, $offset, $initial_value, $expiry): None is false; `initial` None leaves
        /// the arguments out (the item isn't created)
        fn increment(&mut self, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64>;
        /// decrement($key, $offset, $initial_value, $expiry)
        fn decrement(&mut self, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64>;
        /// incrementByKey($server_key, $key, $offset, $initial_value, $expiry)
        fn increment_by_key(&mut self, server_key: &str, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64>;
        /// decrementByKey($server_key, $key, $offset, $initial_value, $expiry)
        fn decrement_by_key(&mut self, server_key: &str, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64>;
        /// getStats($type): the stats of every server that answers, as "host:port" => [name =>
        /// value] (None: false)
        fn get_stats(&mut self, args: Option<&str>) -> Option<Vec<(String, Vec<(String, StatValue)>)>>;
        /// deleteMulti($keys): the result of every key that isn't empty (true or the result code)
        fn delete_multi(&mut self, keys: &[String]) -> Vec<(String, DeleteResult)>;
        /// deleteMulti($keys, $time)
        fn delete_multi_time(&mut self, keys: &[String], time: i64) -> Vec<(String, DeleteResult)>;
        /// deleteMultiByKey($server_key, $keys, $time)
        fn delete_multi_by_key(&mut self, server_key: &str, keys: &[String], time: i64) -> Vec<(String, DeleteResult)>;
        /// delete($key)
        fn delete(&mut self, key: &str) -> bool;
        /// delete($key, $time) (a time is refused by libmemcached: INVALID_ARGUMENTS)
        fn delete_time(&mut self, key: &str, time: i64) -> bool;
        /// deleteByKey($server_key, $key, $time)
        fn delete_by_key(&mut self, server_key: &str, key: &str, time: i64) -> bool;
        /// checkKey($key)
        fn check_key_valid(&mut self, key: &str) -> bool;
        /// getServerByKey($server_key): host, port and weight (always 0); None is false
        fn get_server_by_key(&mut self, server_key: &str) -> Option<(String, u16, u32)>;
        /// getVersion(): "host:port" => "major.minor.micro" of every server (None is false)
        fn get_version(&mut self) -> Option<Vec<(String, String)>>;
        /// getAllKeys(): the keys "stats cachedump" lists on every server (None is false)
        fn get_all_keys(&mut self) -> Option<Vec<String>>;
        /// quit(): memcached_quit(), QUIT on every connection, then they are closed
        fn quit(&mut self) -> bool;
        /// flush($delay): every server
        fn flush(&mut self, delay: u32) -> bool;
    }

    /// getDelayed($keys, $with_cas, $value_cb) / getDelayedByKey(): the callback gets every result
    /// (as PHP calls it with the object and the result array; its return value is ignored); false
    /// where an error stopped the results or none was found
    pub fn get_delayed_with<F: FnMut(&mut Memcached, FetchItem)>(&mut self, server_key: Option<&str>, keys: &[String], with_cas: bool, mut callback: F) -> bool {
        if !self.with(|m| m.mget_request(server_key, keys, with_cas)) {
            return false;
        }
        // php_memc_result_apply() with s_result_callback_apply(): the memcached_st isn't held while
        // the callback runs
        let mut status = MEMCACHED_SUCCESS;
        let mut result = McResult::new();
        loop {
            match self.with(|m| m.apply_step(&mut result, &mut status)) {
                Step::Done => break,
                Step::Skip => continue,
                Step::Item(item) => callback(self, item),
            }
        }
        self.result_code = status;
        !is_error(status)
    }
}

/// memcached_st with the php_memc_user_data_t of the extension
struct Memc {
    servers: Vec<Server>,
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
    /// the result code of the object calling (copied in and out by Memcached::with())
    result_code: i32,
    /// php.ini memcached.compression_threshold / compression_factor
    compression_threshold: usize,
    compression_factor: f64,
    persistent_id: Option<String>,
    last_error: Option<LastError>,
    /// setEncodingKey(): the key and its expansion
    encoding_key: Option<(Vec<u8>, aes::Key)>,
    /// setBucket(): the master and forward server of every bucket, and the replicas
    bucket: Option<(Vec<u32>, Vec<u32>, u32)>,
    /// getLastDisconnectedServer()
    last_disconnected: Option<(String, u16)>,
    /// the result of the memcached_st (memcached_response() without one)
    result: McResult,
    /// the buffer memcached_response() reads a text line or a binary stat into
    buffer: Vec<u8>,
    /// memcached_is_purging()
    purging: bool,
}

impl Memc {
    fn new(persistent_id: Option<&str>) -> Memc {
        Memc {
            servers: vec![],
            behaviors: HashMap::from([
                (OPT_RETRY_TIMEOUT, 2),
                (OPT_CONNECT_TIMEOUT, 4000),
                (OPT_POLL_TIMEOUT, 5000),
                (BEHAVIOR_IO_MSG_WATERMARK, 500),
                (BEHAVIOR_IO_BYTES_WATERMARK, 65 * 1024),
            ]),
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
            persistent_id: persistent_id.map(str::to_string),
            last_error: None,
            encoding_key: None,
            bucket: None,
            last_disconnected: None,
            result: McResult::new(),
            buffer: vec![],
            purging: false,
        }
    }

    fn flag(&self, behavior: i64) -> bool {
        self.behavior(behavior) != 0
    }

    /// memcached_is_replying(): not OPT_NOREPLY
    fn replying(&self) -> bool {
        !self.flag(BEHAVIOR_NOREPLY)
    }

    /// memcached_is_buffering(): OPT_BUFFER_WRITES
    fn buffering(&self) -> bool {
        self.flag(BEHAVIOR_BUFFER_REQUESTS)
    }

    /// memcached_connect() (connect.cc): a server without a socket is connected (and authenticated
    /// with SASL); one that failed isn't tried again before the retry timeout
    fn connect(&mut self, index: usize) -> i32 {
        if self.servers[index].conn.is_some() {
            return MEMCACHED_SUCCESS;
        }
        // SASL needs the binary protocol
        if self.sasl.is_some() && !self.binary() {
            return MEMCACHED_INVALID_ARGUMENTS;
        }
        let server = &self.servers[index];
        if server.next_retry > now() {
            return self.set_error(MEMCACHED_SERVER_TEMPORARILY_DISABLED, 0, None, Some(index), "connect.cc:509");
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
                Err(_) => return self.fail(index, MEMCACHED_HOST_LOOKUP_FAILURE),
            };
            let mut last = Err(std::io::Error::other("no address"));
            for a in addrs {
                last = TcpStream::connect_timeout(&a, timeout);
                if last.is_ok() {
                    break;
                }
            }
            last.map(|s| {
                let _ = s.set_nodelay(self.flag(BEHAVIOR_TCP_NODELAY));
                let _ = s.set_read_timeout(Some(poll));
                Stream::Tcp(s)
            })
        };
        let stream = match stream {
            Ok(s) => s,
            Err(e) => {
                self.set_error(MEMCACHED_CONNECTION_FAILURE, e.raw_os_error().unwrap_or(0), None, Some(index), "io.cc:145");
                return self.fail(index, MEMCACHED_CONNECTION_FAILURE);
            }
        };
        self.servers[index].conn = Some(Conn::new(stream));
        if let Some((user, pass)) = self.sasl.clone() {
            // cyrus-sasl: LIST MECHS, then AUTH PLAIN "user\0user\0pass" (the user as authzid)
            let mut v = user.as_bytes().to_vec();
            v.push(0);
            v.extend_from_slice(user.as_bytes());
            v.push(0);
            v.extend_from_slice(pass.as_bytes());
            let mut status = self.sasl_step(index, &bin_header(0x20, 0, 0, 0, 0), b"", b"");
            if status == Ok(0) {
                status = self.sasl_step(index, &bin_header(0x21, 5, 0, 5 + v.len() as u32, 0), b"PLAIN", &v);
            }
            match status {
                Ok(0) => {}
                Ok(_) => {
                    self.set_error(MEMCACHED_AUTH_FAILURE, 0, None, Some(index), "sasl.cc:257");
                    return self.fail(index, MEMCACHED_AUTH_FAILURE);
                }
                Err(rc) => return self.fail(index, rc),
            }
        }
        MEMCACHED_SUCCESS
    }

    /// a SASL request on a new connection, and the status of its reply
    fn sasl_step(&mut self, index: usize, header: &[u8], key: &[u8], value: &[u8]) -> Result<u16, i32> {
        if !self.io_writev(index, &[header, key, value], true) {
            return Err(MEMCACHED_WRITE_FAILURE);
        }
        let h = self.safe_read(index, 24)?;
        let bodylen = u32::from_be_bytes([h[8], h[9], h[10], h[11]]) as usize;
        self.safe_read(index, bodylen)?;
        Ok(u16::from_be_bytes([h[6], h[7]]))
    }

    /// a server that failed to connect: the socket is closed and it isn't tried before the retry
    /// timeout (memcached_mark_server_for_timeout(), set_last_disconnected_host())
    fn fail(&mut self, index: usize, rc: i32) -> i32 {
        self.close_socket(index);
        if matches!(rc, MEMCACHED_CONNECTION_FAILURE | MEMCACHED_HOST_LOOKUP_FAILURE | MEMCACHED_WRITE_FAILURE | MEMCACHED_READ_FAILURE | MEMCACHED_UNKNOWN_READ_FAILURE | MEMCACHED_TIMEOUT | MEMCACHED_AUTH_FAILURE) {
            self.servers[index].next_retry = now() + self.behavior(OPT_RETRY_TIMEOUT).max(0) as u64;
            let s = &self.servers[index];
            self.last_disconnected = Some((s.host.clone(), s.port));
        }
        rc
    }

    /// memcached_instance_st::close_socket(): the socket closed, the buffers, the replies owed and
    /// the version forgotten
    fn close_socket(&mut self, index: usize) {
        let s = &mut self.servers[index];
        s.conn = None;
        s.cursor = 0;
        s.io_bytes_sent = 0;
        s.version = (u8::MAX, u8::MAX, u8::MAX);
    }

    /// memcached_quit_server(): QUIT on a live socket unless it died (io_death), then it is closed
    /// (memcached_io_reset() is the io_death case)
    fn quit_server(&mut self, index: usize, io_death: bool) {
        let shutting_down = match &self.servers[index].conn {
            Some(c) => c.shutting_down,
            None => return self.close_socket(index),
        };
        if !io_death && !shutting_down {
            // send_quit_message()
            if self.binary() {
                self.vdo(index, &[&bin_header(0x07, 0, 0, 0, 0)], true);
            } else {
                self.vdo(index, &[b"quit\r\n"], true);
            }
            // start_close_socket()
            if let Some(c) = &mut self.servers[index].conn {
                c.stream.shutdown_write();
                c.shutting_down = true;
            }
            // drain_instance(): what the server still sends is read away when requests were buffered
            if self.buffering() {
                while self.io_slurp(index) == MEMCACHED_IN_PROGRESS {}
            }
        }
        self.close_socket(index);
    }

    /// send_quit(): every server quits
    fn send_quit(&mut self) {
        for index in 0..self.servers.len() {
            self.quit_server(index, false);
        }
    }

    /// memcached_quit()
    fn memcached_quit(&mut self) {
        if self.initialize_query() != MEMCACHED_SUCCESS {
            return;
        }
        self.send_quit();
    }

    /// memcached_io_slurp(): what the server sent is read away. In the C the `continue` after a
    /// successful io_wait() sits in a `do { } while (data_read > 0)` loop: it leaves the loop, so only
    /// what is there is read, then poll() waits once until more comes (which stays unread). IN_PROGRESS
    /// (io_wait() failed) makes drain_instance() call it again; CONNECTION_FAILURE ends it.
    fn io_slurp(&mut self, index: usize) -> i32 {
        let Some(fd) = self.servers[index].conn.as_ref().map(|c| c.stream.fd()) else {
            return MEMCACHED_CONNECTION_FAILURE;
        };
        let mut buf = [0u8; MAX_BUFFER];
        loop {
            // the C socket is non-blocking
            // SAFETY: buf is a valid writable buffer of buf.len() bytes
            let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), libc::MSG_DONTWAIT) };
            if n > 0 {
                continue;
            }
            if n == 0 {
                return MEMCACHED_CONNECTION_FAILURE;
            }
            let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            return match errno {
                // `continue`: the loop condition ends it
                libc::EINTR => MEMCACHED_CONNECTION_FAILURE,
                libc::ETIMEDOUT | libc::EAGAIN => {
                    if success(self.io_poll_in(index)) {
                        MEMCACHED_CONNECTION_FAILURE
                    } else {
                        MEMCACHED_IN_PROGRESS
                    }
                }
                _ => MEMCACHED_CONNECTION_FAILURE,
            };
        }
    }

    /// memcached_io_poll() with POLLIN (io_wait()): SUCCESS once the socket is readable, else the
    /// error recorded
    fn io_poll_in(&mut self, index: usize) -> i32 {
        let Some(fd) = self.servers[index].conn.as_ref().map(|c| c.stream.fd()) else {
            return MEMCACHED_CONNECTION_FAILURE;
        };
        let timeout = self.behavior(OPT_POLL_TIMEOUT) as libc::c_int;
        if timeout == 0 {
            return self.set_error(MEMCACHED_TIMEOUT, 0, Some("timeout was set to zero"), Some(index), "io.cc:163");
        }
        loop {
            let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            // SAFETY: pfd is one valid pollfd
            let active = unsafe { libc::poll(&mut pfd, 1, timeout) };
            if active == -1 {
                let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                if errno == libc::EINTR {
                    continue;
                }
                return self.set_errno_detail(errno, Some("poll()"), Some(index), "io.cc:208");
            }
            if active == 0 {
                let rc = self.io_sock_err(index, fd, "getsockopt() after poll() timed out");
                if rc != MEMCACHED_SUCCESS {
                    return rc;
                }
                return self.set_error(MEMCACHED_TIMEOUT, 0, Some("time out"), Some(index), "io.cc:220");
            }
            if pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                let rc = self.io_sock_err(index, fd, "poll(POLLERR|POLLHUP|POLLNVAL)");
                if rc != MEMCACHED_SUCCESS {
                    self.quit_server(index, true);
                    return rc;
                }
            }
            if pfd.revents & libc::POLLIN != 0 {
                return MEMCACHED_SUCCESS;
            }
        }
    }

    /// io_sock_err(): the socket's pending error (SO_ERROR) recorded, if any
    fn io_sock_err(&mut self, index: usize, fd: RawFd, msg: &str) -> i32 {
        let mut err: libc::c_int = 0;
        let mut len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        // SAFETY: err and len are valid for getsockopt(SO_ERROR)
        let r = unsafe { libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_ERROR, &mut err as *mut libc::c_int as *mut libc::c_void, &mut len) };
        if r == -1 {
            let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            return self.set_errno_detail(errno, Some("getsockopt()"), Some(index), "io.cc:140");
        }
        if err != 0 {
            return self.set_errno_detail(err, Some(msg), Some(index), "io.cc:145");
        }
        MEMCACHED_SUCCESS
    }

    /// memcached_vdo(): the request written (sent with `with_flush`, else left in the write buffer),
    /// one more reply owed where the server replies
    fn vdo(&mut self, index: usize, parts: &[&[u8]], with_flush: bool) -> i32 {
        let rc = self.connect(index);
        if failed(rc) {
            return rc;
        }
        if !self.io_writev(index, parts, with_flush) {
            // the write recorded its error (a failed purge didn't: the C records a WRITE_FAILURE)
            let rc = match self.get_last_error_code() {
                MEMCACHED_SUCCESS => MEMCACHED_WRITE_FAILURE,
                rc => rc,
            };
            self.quit_server(index, true);
            return rc;
        }
        if self.replying() {
            self.servers[index].cursor += 1;
        }
        rc
    }

    /// memcached_io_writev()
    fn io_writev(&mut self, index: usize, parts: &[&[u8]], with_flush: bool) -> bool {
        for part in parts {
            if !part.is_empty() && !self.io_write(index, part, false) {
                return false;
            }
        }
        if with_flush && !self.io_write(index, b"", true) {
            return false;
        }
        true
    }

    /// _io_write(): into the write buffer, which is sent when it is full (and at the end with
    /// `with_flush`); memcached_io_write(instance) is an empty write with `with_flush`
    fn io_write(&mut self, index: usize, mut data: &[u8], with_flush: bool) -> bool {
        while !data.is_empty() {
            let Some(c) = &mut self.servers[index].conn else {
                return false;
            };
            let n = (MAX_BUFFER - c.wbuf.len()).min(data.len());
            c.wbuf.extend_from_slice(&data[..n]);
            data = &data[n..];
            if c.wbuf.len() == MAX_BUFFER && !self.io_flush(index) {
                return false;
            }
        }
        if with_flush && !self.io_flush(index) {
            return false;
        }
        true
    }

    /// io_flush(): the replies purged where too many are owed, then the write buffer sent
    fn io_flush(&mut self, index: usize) -> bool {
        if !self.purge(index) {
            return false;
        }
        let Some(c) = &mut self.servers[index].conn else {
            return false;
        };
        let data = std::mem::take(&mut c.wbuf);
        let sent = data.len() as u32;
        let res = c.stream.write_all(&data);
        c.wbuf = data;
        c.wbuf.clear();
        match res {
            Ok(()) => {
                let s = &mut self.servers[index];
                s.io_bytes_sent = s.io_bytes_sent.wrapping_add(sent);
                true
            }
            Err(e) => {
                self.quit_server(index, true);
                self.set_errno(e.raw_os_error().unwrap_or(0), Some(index), "io.cc:346");
                false
            }
        }
    }

    /// memcached_purge(): with at least IO_MSG_WATERMARK replies owed (or IO_BYTES_WATERMARK bytes
    /// sent since the last read and two replies owed) the write buffer is sent and all the replies
    /// but the last read away
    fn purge(&mut self, index: usize) -> bool {
        let msg_watermark = self.behavior(BEHAVIOR_IO_MSG_WATERMARK) as u32;
        let bytes_watermark = self.behavior(BEHAVIOR_IO_BYTES_WATERMARK) as u32;
        let s = &self.servers[index];
        if self.purging || (s.cursor < msg_watermark && s.io_bytes_sent < bytes_watermark) || (s.io_bytes_sent >= bytes_watermark && s.cursor < 2) {
            return true;
        }
        self.purging = true;
        if !self.io_write(index, b"", true) {
            self.purging = false;
            return false;
        }
        let mut is_successful = true;
        let no_msg = self.servers[index].cursor;
        if no_msg > 1 {
            let mut result = McResult::new();
            for _ in 0..no_msg - 1 {
                result.reset();
                let rc = self.read_one_response(index, &mut result, SMALL_STRING_LEN);
                if matches!(rc, MEMCACHED_PROTOCOL_ERROR | MEMCACHED_UNKNOWN_READ_FAILURE | MEMCACHED_READ_FAILURE) {
                    is_successful = false;
                }
                if rc == MEMCACHED_TIMEOUT {
                    break;
                }
            }
        }
        self.purging = false;
        is_successful
    }

    /// _io_fill(): the read buffer filled with what the server sent (it was empty)
    fn io_fill(&mut self, index: usize) -> i32 {
        loop {
            let Some(c) = &mut self.servers[index].conn else {
                return MEMCACHED_CONNECTION_FAILURE;
            };
            match c.stream.read(&mut c.rbuf) {
                Ok(0) => {
                    self.quit_server(index, true);
                    return self.set_error(MEMCACHED_CONNECTION_FAILURE, 0, Some("::rec() returned zero, server has disconnected"), Some(index), "io.cc:433");
                }
                Ok(n) => {
                    c.rpos = 0;
                    c.rlen = n;
                    self.servers[index].io_bytes_sent = 0;
                    return MEMCACHED_SUCCESS;
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                // the poll timeout (io_wait())
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                    return self.set_error(MEMCACHED_TIMEOUT, 0, Some("time out"), Some(index), "io.cc:220");
                }
                Err(e) => {
                    self.quit_server(index, true);
                    return self.set_errno(e.raw_os_error().unwrap_or(0), Some(index), "io.cc:416");
                }
            }
        }
    }

    /// memcached_safe_read(): `n` bytes from the read buffer, filled as needed
    fn safe_read(&mut self, index: usize, n: usize) -> Result<Vec<u8>, i32> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            match &self.servers[index].conn {
                None => return Err(MEMCACHED_CONNECTION_FAILURE),
                Some(c) if c.rlen == 0 => {
                    let rc = self.io_fill(index);
                    if fatal(rc) {
                        return Err(rc);
                    }
                }
                Some(_) => {}
            }
            let Some(c) = &mut self.servers[index].conn else {
                return Err(MEMCACHED_CONNECTION_FAILURE);
            };
            let take = (n - out.len()).min(c.rlen);
            out.extend_from_slice(&c.rbuf[c.rpos..c.rpos + take]);
            c.rpos += take;
            c.rlen -= take;
        }
        Ok(out)
    }

    /// memcached_io_readline(): a line with its "\n" (PROTOCOL_ERROR at `size` bytes without one)
    fn io_readline(&mut self, index: usize, size: usize) -> Result<Vec<u8>, i32> {
        let mut line = vec![];
        loop {
            match &self.servers[index].conn {
                None => return Err(MEMCACHED_CONNECTION_FAILURE),
                Some(c) if c.rlen == 0 => {
                    let rc = self.io_fill(index);
                    if failed(rc) {
                        return Err(rc);
                    }
                }
                Some(_) => {}
            }
            let Some(c) = &mut self.servers[index].conn else {
                return Err(MEMCACHED_CONNECTION_FAILURE);
            };
            while c.rlen > 0 && line.len() < size {
                let b = c.rbuf[c.rpos];
                c.rpos += 1;
                c.rlen -= 1;
                line.push(b);
                if b == b'\n' {
                    return Ok(line);
                }
            }
            if line.len() == size {
                return Err(MEMCACHED_PROTOCOL_ERROR);
            }
        }
    }

    /// memcached_response() with the result of the memcached_st
    fn response_root(&mut self, index: usize, buffer_length: usize) -> i32 {
        let mut result = std::mem::replace(&mut self.result, McResult::new());
        let rc = self.response(index, &mut result, buffer_length);
        self.result = result;
        rc
    }

    /// memcached_response(): the write buffer sent first in no-block mode; over the text protocol
    /// the replies owed before the last are read away, over the binary protocol the next reply is
    /// read, whatever request it answers
    fn response(&mut self, index: usize, result: &mut McResult, buffer_length: usize) -> i32 {
        if self.flag(BEHAVIOR_NO_BLOCK) {
            self.io_write(index, b"", true);
        }
        if !self.binary() && self.servers[index].cursor > 1 {
            let mut junked = McResult::new();
            while self.servers[index].cursor > 1 {
                let rc = self.read_one_response(index, &mut junked, buffer_length);
                if fatal(rc) {
                    return rc;
                }
            }
        }
        self.read_one_response(index, result, buffer_length)
    }

    /// _read_one_response(): one reply owed less; a fatal error resets the connection
    fn read_one_response(&mut self, index: usize, result: &mut McResult, buffer_length: usize) -> i32 {
        let s = &mut self.servers[index];
        s.cursor = s.cursor.saturating_sub(1);
        let rc = if self.binary() {
            loop {
                let rc = self.binary_read_one_response(index, result, buffer_length);
                if rc != MEMCACHED_FETCH_NOTFINISHED {
                    break rc;
                }
            }
        } else {
            self.textual_read_one_response(index, result, buffer_length)
        };
        if fatal(rc) {
            self.quit_server(index, true);
        }
        rc
    }

    /// the major, minor and micro version a VERSION reply gives (the strtol()s of the response
    /// readers; macOS sets EINVAL where there are no digits)
    fn read_version(&mut self, index: usize, v: &[u8], at: [&str; 3]) -> i32 {
        let fail = |m: &mut Memc, what: &str, at: &str| {
            m.servers[index].version = (u8::MAX, u8::MAX, u8::MAX);
            m.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, Some(&format!("strtol() failed to parse {what} version")), Some(index), at)
        };
        let (major, end, err) = c_strtol(v);
        if err || major == i64::MIN || major == i64::MAX || major > 255 || major == 0 {
            return fail(self, "major", at[0]);
        }
        let mut p = end + 1;
        let (minor, end, err) = c_strtol(v.get(p..).unwrap_or_default());
        if err || minor == i64::MIN || minor == i64::MAX || minor > 255 {
            return fail(self, "minor", at[1]);
        }
        p += end + 1;
        let (micro, _, err) = c_strtol(v.get(p..).unwrap_or_default());
        if err || micro == i64::MIN || micro == i64::MAX || micro > 255 {
            return fail(self, "micro", at[2]);
        }
        self.servers[index].version = (major as u8, minor as u8, micro as u8);
        MEMCACHED_SUCCESS
    }

    /// textual_read_one_response()
    fn textual_read_one_response(&mut self, index: usize, result: &mut McResult, buffer_length: usize) -> i32 {
        let line = match self.io_readline(index, buffer_length) {
            Ok(l) => l,
            Err(rc) => return rc,
        };
        self.buffer.clone_from(&line);
        // the message after the error word, to the end of the line
        let message = |word: &str| {
            let rest = &line[word.len()..];
            let rest = rest.strip_prefix(b" ").unwrap_or(rest);
            let end = rest.iter().position(|c| *c == b'\r' || *c == b'\n').unwrap_or(rest.len());
            String::from_utf8_lossy(&rest[..end]).into_owned()
        };
        match line[0] {
            b'V' if line.starts_with(b"VALUE") => {
                self.servers[index].cursor += 1;
                return self.textual_value_fetch(index, &line, result);
            }
            b'V' if line.starts_with(b"VERSION") => {
                let sp = line.iter().position(|c| *c == b' ').unwrap_or(line.len());
                return self.read_version(index, &line[sp..], ["response.cc:208", "response.cc:219", "response.cc:230"]);
            }
            b'O' if line.starts_with(b"OK") => return MEMCACHED_SUCCESS,
            b'S' if line.starts_with(b"STAT") => {
                self.servers[index].cursor += 1;
                return MEMCACHED_STAT;
            }
            b'S' if line.starts_with(b"SERVER_ERROR") => {
                if line.len() == "SERVER_ERROR".len() {
                    return MEMCACHED_SERVER_ERROR;
                }
                if line.starts_with(b"SERVER_ERROR object too large for cache") {
                    return MEMCACHED_E2BIG;
                }
                if line.starts_with(b"SERVER_ERROR out of memory") || line.starts_with(b"SERVER_ERROR Out of memory") {
                    return MEMCACHED_SERVER_MEMORY_ALLOCATION_FAILURE;
                }
                let m = message("SERVER_ERROR");
                return self.set_error(MEMCACHED_SERVER_ERROR, 0, Some(&m), Some(index), "response.cc:285");
            }
            b'S' if line.starts_with(b"STOR") => return MEMCACHED_STORED,
            b'D' if line.starts_with(b"DELETED") => return MEMCACHED_DELETED,
            b'N' if line.starts_with(b"NOT_FOUND") => return MEMCACHED_NOTFOUND,
            b'N' if line.starts_with(b"NOT_STORED") => return MEMCACHED_NOTSTORED,
            b'E' if line.starts_with(b"END") => return MEMCACHED_END,
            b'E' if line.starts_with(b"ERROR") => return MEMCACHED_ERROR,
            b'E' if line.starts_with(b"EXISTS") => return MEMCACHED_DATA_EXISTS,
            b'T' if line.starts_with(b"TOUCHED") => return MEMCACHED_SUCCESS,
            b'I' if line.starts_with(b"ITEM") => {
                self.servers[index].cursor += 1;
                return MEMCACHED_ITEM;
            }
            b'C' if line.starts_with(b"CLIENT_ERROR") => {
                let m = message("CLIENT_ERROR");
                return self.set_error(MEMCACHED_CLIENT_ERROR, 0, Some(&m), Some(index), "response.cc:385");
            }
            b'0'..=b'9' => {
                // strtoull()
                let mut v: u64 = 0;
                let mut overflow = false;
                for c in line.iter().take_while(|c| c.is_ascii_digit()) {
                    match v.checked_mul(10).and_then(|v| v.checked_add((c - b'0') as u64)) {
                        Some(n) => v = n,
                        None => overflow = true,
                    }
                }
                if overflow {
                    result.numeric = u64::MAX;
                    return self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, Some("Numeric response was out of range"), Some(index), "response.cc:406");
                }
                result.numeric = v;
                return MEMCACHED_SUCCESS;
            }
            _ => {}
        }
        let text = String::from_utf8_lossy(&line).into_owned();
        self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, Some(&text), Some(index), "response.cc:437")
    }

    /// textual_value_fetch(): "VALUE key flags length[ cas]", then the value (decrypted with an
    /// encoding key); the key without the prefix
    fn textual_value_fetch(&mut self, index: usize, line: &[u8], result: &mut McResult) -> i32 {
        result.reset();
        let at = |p: usize| line.get(p).copied().unwrap_or(0);
        let mut p = 6;
        let mut prefix_length = self.prefix_key.len();
        while !(at(p).is_ascii_control() || at(p) == b' ') {
            if prefix_length == 0 {
                result.key.push(at(p));
            } else {
                prefix_length -= 1;
            }
            p += 1;
        }
        // strtoul()/strtoull() of the digits (EINVAL without one, ERANGE past the type)
        let number = |p: &mut usize| -> Option<u64> {
            let start = *p;
            let mut v: u64 = 0;
            while at(*p).is_ascii_digit() {
                v = v.checked_mul(10)?.checked_add((at(*p) - b'0') as u64)?;
                *p += 1;
            }
            (*p > start).then_some(v)
        };
        p += 1;
        let Some(flags) = number(&mut p) else {
            return self.read_error(index);
        };
        result.flags = flags as u32;
        p += 1;
        let Some(length) = number(&mut p) else {
            return self.read_error(index);
        };
        if at(p) != b'\r' {
            p += 1;
            result.cas = number(&mut p).unwrap_or(0);
        }
        let mut value = match self.safe_read(index, length as usize + 2) {
            Ok(v) => v,
            Err(rc) => return rc,
        };
        value.truncate(length as usize);
        if !value.is_empty() {
            if let Some((_, k)) = &self.encoding_key {
                match k.decrypt(&value) {
                    Some(v) => value = v,
                    None => {
                        let rc = self.set_error(MEMCACHED_FAILURE, 0, Some("hashkit_decrypt() failed"), None, "response.cc:149");
                        result.reset();
                        return rc;
                    }
                }
            }
        }
        result.value = value;
        MEMCACHED_SUCCESS
    }

    /// read_error of textual_value_fetch(): memcached_io_reset()
    fn read_error(&mut self, index: usize) -> i32 {
        self.quit_server(index, true);
        MEMCACHED_PARTIAL_READ
    }

    /// binary_read_one_response(): the reply is read by its opcode; an error of a quiet storage
    /// command is skipped (FETCH_NOTFINISHED)
    fn binary_read_one_response(&mut self, index: usize, result: &mut McResult, buffer_length: usize) -> i32 {
        let h = match self.safe_read(index, 24) {
            Ok(h) => h,
            Err(rc) => return rc,
        };
        if h[0] != 0x81 {
            return self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, None, Some(index), "response.cc:456");
        }
        let opcode = h[1];
        let keylen = u16::from_be_bytes([h[2], h[3]]) as usize;
        let extlen = h[4] as usize;
        let status = u16::from_be_bytes([h[6], h[7]]);
        let mut bodylen = u32::from_be_bytes([h[8], h[9], h[10], h[11]]) as usize;
        let cas = u64::from_be_bytes([h[16], h[17], h[18], h[19], h[20], h[21], h[22], h[23]]);
        if status == 0x00 || status == 0x21 {
            match opcode {
                // GETKQ, GETK
                0x0d | 0x0c => {
                    // the reply of a GETKQ is owed besides the NOOP's
                    if opcode == 0x0d {
                        self.servers[index].cursor += 1;
                    }
                    result.reset();
                    result.cas = cas;
                    let Ok(f) = self.safe_read(index, 4) else {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    result.flags = u32::from_be_bytes([f[0], f[1], f[2], f[3]]);
                    bodylen = bodylen.wrapping_sub(extlen);
                    let Ok(mut key) = self.safe_read(index, keylen) else {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    if !key.is_empty() {
                        let ns = self.prefix_key.len();
                        if ns > 0 && ns >= key.len() {
                            return self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, None, Some(index), "response.cc:505");
                        }
                        key.drain(..ns);
                    }
                    result.key = key;
                    bodylen = bodylen.wrapping_sub(keylen);
                    let Ok(value) = self.safe_read(index, bodylen) else {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    result.value = value;
                }
                // INCREMENT, DECREMENT
                0x05 | 0x06 => {
                    if bodylen != 8 {
                        result.numeric = u64::MAX;
                        return self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, None, Some(index), "response.cc:534");
                    }
                    let Ok(v) = self.safe_read(index, 8) else {
                        result.numeric = u64::MAX;
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    result.numeric = u64::from_be_bytes([v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]]);
                }
                // SASL_LIST_MECHS
                0x20 => {
                    if keylen != 0 || bodylen + 1 > buffer_length {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    }
                    match self.safe_read(index, bodylen) {
                        Ok(b) => self.buffer = b,
                        Err(_) => return MEMCACHED_UNKNOWN_READ_FAILURE,
                    }
                }
                // VERSION
                0x0b => {
                    let Ok(v) = self.safe_read(index, bodylen) else {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    let rc = self.read_version(index, &v, ["response.cc:570", "response.cc:581", "response.cc:592"]);
                    if rc != MEMCACHED_SUCCESS {
                        return rc;
                    }
                }
                // TOUCH
                0x1c => {
                    let mut rc = MEMCACHED_SUCCESS;
                    if bodylen == 4 {
                        if let Err(e) = self.safe_read(index, 4) {
                            rc = e;
                        }
                    }
                    return self.set_error(rc, 0, None, Some(index), "response.cc:614");
                }
                // FLUSH, QUIT, SET, ADD, REPLACE, APPEND, PREPEND, DELETE
                0x08 | 0x07 | 0x01 | 0x02 | 0x03 | 0x0e | 0x0f | 0x04 => return MEMCACHED_SUCCESS,
                // NOOP
                0x0a => return MEMCACHED_END,
                // STAT: the key and the value into the buffer ("key\0value")
                0x10 => {
                    if bodylen == 0 {
                        return MEMCACHED_END;
                    }
                    if bodylen + 1 > buffer_length {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    }
                    let Ok(mut b) = self.safe_read(index, keylen) else {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    let Ok(v) = self.safe_read(index, bodylen.wrapping_sub(keylen)) else {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    b.push(0);
                    b.extend_from_slice(&v);
                    self.buffer = b;
                }
                // SASL_AUTH, SASL_STEP
                0x21 | 0x22 => {
                    result.reset();
                    result.cas = cas;
                    let Ok(v) = self.safe_read(index, bodylen) else {
                        return MEMCACHED_UNKNOWN_READ_FAILURE;
                    };
                    result.value = v;
                }
                _ => return self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, None, Some(index), "response.cc:671"),
            }
        } else if bodylen > 0 {
            // the error message is thrown away
            while bodylen > 0 {
                let nr = bodylen.min(SMALL_STRING_LEN);
                if self.safe_read(index, nr).is_err() {
                    return self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, None, Some(index), "response.cc:681");
                }
                bodylen -= nr;
            }
            // SETQ, ADDQ, REPLACEQ, APPENDQ, PREPENDQ
            if matches!(opcode, 0x11 | 0x12 | 0x13 | 0x19 | 0x1a) {
                return MEMCACHED_FETCH_NOTFINISHED;
            }
        }
        match status {
            0x00 => MEMCACHED_SUCCESS,
            0x01 => MEMCACHED_NOTFOUND,
            0x02 => MEMCACHED_DATA_EXISTS,
            0x05 => MEMCACHED_NOTSTORED,
            0x03 => MEMCACHED_E2BIG,
            0x82 => MEMCACHED_MEMORY_ALLOCATION_FAILURE,
            0x21 => MEMCACHED_AUTH_CONTINUE,
            0x20 => MEMCACHED_AUTH_FAILURE,
            // EINVAL, UNKNOWN_COMMAND, a non-numeric value of incr/decr …
            _ => self.set_error(MEMCACHED_UNKNOWN_READ_FAILURE, 0, None, Some(index), "response.cc:737"),
        }
    }

    /// memcached_io_get_readable_server(): the first server with data in its read buffer, else
    /// the first that owes replies when at most one does, else the first in the list poll() finds
    /// readable
    fn get_readable_server(&mut self) -> Option<usize> {
        let mut fds = vec![];
        for (x, s) in self.servers.iter().enumerate() {
            if s.conn.as_ref().is_some_and(|c| c.rlen > 0) {
                return Some(x);
            }
            if s.cursor > 0 {
                fds.push(libc::pollfd { fd: s.conn.as_ref().map_or(-1, |c| c.stream.fd()), events: libc::POLLIN, revents: 0 });
            }
        }
        if fds.len() < 2 {
            return self.servers.iter().position(|s| s.cursor > 0);
        }
        let timeout = self.behavior(OPT_POLL_TIMEOUT) as libc::c_int;
        // SAFETY: fds is a valid array of fds.len() pollfd structures
        let active = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if active == -1 {
            let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            self.set_errno(errno, None, "io.cc:715");
            return None;
        }
        if active == 0 {
            return None;
        }
        let fd = fds.iter().find(|f| f.revents & libc::POLLIN != 0)?.fd;
        self.servers.iter().position(|s| s.conn.as_ref().is_some_and(|c| c.stream.fd() == fd))
    }

    /// memcached_fetch_result(): the next result of an mget from the servers that owe replies (true),
    /// or none with the end status (END, NOTFOUND, CONNECTION_FAILURE or the error)
    fn fetch_result(&mut self, result: &mut McResult) -> (bool, i32) {
        // MAXIMUM_RETURN: the loop never ran
        let mut error = MEMCACHED_MAXIMUM_RETURN;
        let mut connection_failures = false;
        while let Some(server) = self.get_readable_server() {
            error = self.response(server, result, DEFAULT_COMMAND_SIZE);
            match error {
                MEMCACHED_IN_PROGRESS => continue,
                MEMCACHED_CONNECTION_FAILURE => {
                    connection_failures = true;
                    continue;
                }
                MEMCACHED_SUCCESS => {
                    result.count += 1;
                    return (true, error);
                }
                MEMCACHED_END => self.servers[server].cursor = 0,
                MEMCACHED_NOTFOUND => {}
                _ => break,
            }
        }
        if error == MEMCACHED_NOTFOUND && result.count > 0 {
            error = MEMCACHED_END;
        } else if error == MEMCACHED_MAXIMUM_RETURN && result.count > 0 {
            error = MEMCACHED_END;
        } else if error == MEMCACHED_MAXIMUM_RETURN {
            error = MEMCACHED_NOTFOUND;
        } else if connection_failures {
            error = MEMCACHED_CONNECTION_FAILURE;
        } else if error == MEMCACHED_SUCCESS {
            error = MEMCACHED_END;
        } else if result.count == 0 {
            error = MEMCACHED_NOTFOUND;
        }
        // we have completed reading data
        result.count = 0;
        result.value.clear();
        (false, error)
    }

    /// memcached_flush_buffers(): the write buffer of every server sent
    fn memcached_flush_buffers(&mut self) -> i32 {
        let mut ret = MEMCACHED_SUCCESS;
        for x in 0..self.servers.len() {
            if self.servers[x].conn.as_ref().is_some_and(|c| !c.wbuf.is_empty()) && !self.io_write(x, b"", true) {
                ret = MEMCACHED_SOME_ERRORS;
            }
        }
        ret
    }

    /// flushBuffers()
    pub fn flush_buffers(&mut self) -> bool {
        self.memcached_flush_buffers() == MEMCACHED_SUCCESS
    }

    /// getLastErrorCode(): memcached_last_error()
    pub fn get_last_error_code(&self) -> i32 {
        self.last_error.as_ref().map_or(MEMCACHED_SUCCESS, |e| e.rc)
    }

    /// getLastErrorMessage(): memcached_last_error_message() (`(<memcached_st address>) <message>
    /// -> <source>:<line>` as libmemcached formats it)
    pub fn get_last_error_message(&self) -> String {
        match &self.last_error {
            Some(e) if !e.message.is_empty() => e.message.clone(),
            Some(e) => strerror(e.rc).to_string(),
            None => strerror(MEMCACHED_SUCCESS).to_string(),
        }
    }

    /// getLastErrorErrno(): memcached_last_error_errno()
    pub fn get_last_error_errno(&self) -> i32 {
        self.last_error.as_ref().map_or(0, |e| e.errno)
    }

    /// _set() of libmemcached/error.cc: the error a query records; `host` is the server of an
    /// instance error (" host: <host>:<port>" after the detail)
    fn set_error(&mut self, rc: i32, errno: i32, detail: Option<&str>, host: Option<usize>, at: &str) -> i32 {
        // only a fatal code is recorded (and a CLIENT_ERROR of a server)
        if !fatal(rc) && !(host.is_some() && rc == MEMCACHED_CLIENT_ERROR) {
            return rc;
        }
        let mut text = detail.unwrap_or_default().to_string();
        if let Some(i) = host {
            if !text.is_empty() {
                text.push_str(", ");
            }
            let s = &self.servers[i];
            if s.host.starts_with('/') {
                text.push_str(&format!(" socket: {}", s.host));
            } else {
                text.push_str(&format!(" host: {}:{}", s.host, s.port));
            }
        }
        let ptr = format!("{:p}", self as *const Memc);
        let at = format!("{SOURCE_DIR}{at}");
        let message = if rc == MEMCACHED_CLIENT_ERROR && !text.is_empty() {
            format!("({ptr}) {text}")
        } else if errno != 0 {
            let err = std::io::Error::from_raw_os_error(errno).to_string();
            let err = err.split(" (os error").next().unwrap_or_default().to_string();
            if text.is_empty() {
                format!("({ptr}) {}({err}) -> {at}", strerror(rc))
            } else {
                format!("({ptr}) {}({err}), {text} -> {at}", strerror(rc))
            }
        } else if text.is_empty() {
            format!("({ptr}) {} -> {at}", strerror(rc))
        } else {
            format!("({ptr}) {}, {text} -> {at}", strerror(rc))
        };
        self.last_error = Some(LastError { rc, errno, message });
        rc
    }

    /// memcached_set_errno(): MEMCACHED_ERRNO, or the code a few errnos stand for
    fn set_errno(&mut self, errno: i32, host: Option<usize>, at: &str) -> i32 {
        self.set_errno_detail(errno, None, host, at)
    }

    /// memcached_set_errno() with a message
    fn set_errno_detail(&mut self, errno: i32, detail: Option<&str>, host: Option<usize>, at: &str) -> i32 {
        let rc = match errno {
            libc::ENOTCONN | libc::ECONNRESET | libc::ECONNREFUSED => MEMCACHED_CONNECTION_FAILURE,
            libc::EINVAL => MEMCACHED_INVALID_ARGUMENTS,
            _ => MEMCACHED_ERRNO,
        };
        self.set_error(rc, errno, detail, host, at)
    }

    /// initialize_query(): NO_SERVERS without servers, else the last error and the result of the
    /// memcached_st cleared
    fn initialize_query(&mut self) -> i32 {
        if self.servers.is_empty() {
            return self.set_error(MEMCACHED_NO_SERVERS, 0, None, None, "initialize_query.cc:32");
        }
        self.last_error = None;
        self.result.reset();
        MEMCACHED_SUCCESS
    }

    fn begin_query(&mut self) -> Result<(), i32> {
        match self.initialize_query() {
            MEMCACHED_SUCCESS => Ok(()),
            rc => Err(rc),
        }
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
        self.set_option_impl(option, value)
    }

    fn set_option_impl(&mut self, option: i64, value: OptValue) -> bool {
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
                        self.behavior_set(option, v);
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

    /// memcached_behavior_set() of a flag or a number: the behaviors the connections depend on
    /// close them (send_quit()), the binary protocol before it changes
    fn behavior_set(&mut self, option: i64, v: i64) {
        if option == BEHAVIOR_BINARY_PROTOCOL || option == BEHAVIOR_USE_UDP {
            self.send_quit();
            if option == BEHAVIOR_BINARY_PROTOCOL && v != 0 {
                self.behaviors.insert(OPT_VERIFY_KEY, 0);
            }
        }
        self.behaviors.insert(option, v);
        if matches!(option, BEHAVIOR_NO_BLOCK | BEHAVIOR_BUFFER_REQUESTS | BEHAVIOR_TCP_NODELAY | BEHAVIOR_TCP_KEEPALIVE | BEHAVIOR_SOCKET_SEND_SIZE | BEHAVIOR_SOCKET_RECV_SIZE | BEHAVIOR_TCP_KEEPIDLE) {
            self.send_quit();
        }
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
        // s_memc_set_status(intern, MEMCACHED_SUCCESS, 0)
        self.result_code = MEMCACHED_SUCCESS;
        for (host, port, weight) in servers {
            let host = if host.is_empty() { "localhost".to_string() } else { host.clone() };
            let port = if host.starts_with('/') { 0 } else if *port == 0 { DEFAULT_PORT } else { *port };
            self.servers.push(Server { host, port, weight: if *weight == 0 { 1 } else { *weight }, next_retry: 0, conn: None, cursor: 0, io_bytes_sent: 0, version: (u8::MAX, u8::MAX, u8::MAX) });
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

    /// resetServerList() (memcached_servers_reset(): every connection quits)
    pub fn reset_server_list(&mut self) -> bool {
        self.send_quit();
        self.servers.clear();
        self.continuum.clear();
        self.last_disconnected = None;
        true
    }

    /// setSaslAuthData($username, $password): only over the binary protocol (E_WARNING "SASL is
    /// only supported with binary protocol" otherwise); the connections quit and the servers are
    /// tried again
    pub fn set_sasl_auth_data(&mut self, username: &str, password: &str) -> bool {
        if !self.binary() {
            return false;
        }
        self.send_quit();
        for s in &mut self.servers {
            s.next_retry = 0;
        }
        self.sasl = Some((username.into(), password.into()));
        self.result_code = MEMCACHED_SUCCESS;
        true
    }

    /// setEncodingKey($key): the values are encrypted with AES (hashkit_key()); the text protocol
    /// decrypts what it reads, the binary protocol doesn't
    pub fn set_encoding_key(&mut self, key: &[u8]) -> bool {
        self.encoding_key = Some((key.to_vec(), aes::Key::new(key)));
        self.result_code = MEMCACHED_SUCCESS;
        true
    }

    /// setBucket($host_map, $forward_map, $replicas): the virtual buckets (memcached_bucket_set());
    /// false with an E_WARNING for an empty map, maps of different lengths, a negative replica
    /// count or a negative server index
    pub fn set_bucket(&mut self, host_map: &[i64], forward_map: Option<&[i64]>, replicas: i64) -> bool {
        if host_map.is_empty() || forward_map.is_some_and(|f| f.len() != host_map.len()) || replicas < 0 {
            return false;
        }
        if host_map.iter().chain(forward_map.unwrap_or_default()).any(|v| *v < 0) {
            return false;
        }
        self.set_distribution(DISTRIBUTION_VIRTUAL_BUCKET);
        let masters = host_map.iter().map(|v| *v as u32).collect();
        let forwards = match forward_map {
            Some(f) => f.iter().map(|v| *v as u32).collect(),
            None => vec![0; host_map.len()],
        };
        self.bucket = Some((masters, forwards, replicas as u32));
        self.result_code = MEMCACHED_SUCCESS;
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
            // memcached_virtual_bucket_get(): the size is taken for a power of two (a server
            // index past the list, which crashes libmemcached, wraps around here)
            DISTRIBUTION_VIRTUAL_BUCKET => {
                let i = match &self.bucket {
                    Some((masters, _, _)) => masters[(hash & (masters.len() as u32).wrapping_sub(1)) as usize] as usize,
                    None => (hash & (self.servers.len() as u32 - 1)) as usize,
                };
                i % self.servers.len()
            }
            _ => hash as usize % self.servers.len(),
        }
    }

    fn binary(&self) -> bool {
        self.behavior(OPT_BINARY_PROTOCOL) != 0
    }

    /// memcached_key_test() of one key, with the error it records
    fn key_test_set(&mut self, key: &[u8]) -> bool {
        if key.is_empty() || key.len() >= 251 {
            self.set_error(MEMCACHED_BAD_KEY_PROVIDED, 0, Some("Key provided was too long."), None, "key.cc:65");
            return false;
        }
        if !self.binary() && self.behavior(OPT_VERIFY_KEY) != 0 && !key.iter().all(u8::is_ascii_graphic) {
            self.set_error(MEMCACHED_BAD_KEY_PROVIDED, 0, Some("Key provided had invalid character."), None, "key.cc:73");
            return false;
        }
        true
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
        self.get_impl(None, key, false).map(|e| e.value)
    }

    pub fn get_extended(&mut self, key: &str) -> Option<Extended> {
        self.get_impl(None, key, true)
    }

    pub fn get_by_key(&mut self, server_key: &str, key: &str) -> Option<Value> {
        self.get_impl(Some(server_key), key, false).map(|e| e.value)
    }

    pub fn get_by_key_extended(&mut self, server_key: &str, key: &str) -> Option<Extended> {
        self.get_impl(Some(server_key), key, true)
    }

    /// php_memc_get_impl(): "gets" in the text protocol only for GET_EXTENDED; the first result
    /// (s_get_apply_fn() stops after one, the rest is fetched away)
    fn get_impl(&mut self, server_key: Option<&str>, key: &str, extended: bool) -> Option<Extended> {
        self.result_code = MEMCACHED_SUCCESS;
        if !self.check_key(key) {
            return None;
        }
        let mut found = None;
        self.mget_apply(server_key, &[key.to_string()], extended, |_, item| {
            found = Some(Extended { value: item.value, cas: item.cas, flags: item.flags });
            false
        });
        if is_error(self.result_code) {
            return None;
        }
        found
    }

    pub fn get_multi(&mut self, keys: &[String]) -> Option<Vec<(String, Value)>> {
        self.get_multi_impl(None, keys, false).map(|items| items.into_iter().map(|(k, e)| (k, e.value)).collect())
    }

    pub fn get_multi_extended(&mut self, keys: &[String]) -> Option<Vec<(String, Extended)>> {
        self.get_multi_impl(None, keys, true)
    }

    pub fn get_multi_by_key(&mut self, server_key: &str, keys: &[String]) -> Option<Vec<(String, Value)>> {
        self.get_multi_impl(Some(server_key), keys, false).map(|items| items.into_iter().map(|(k, e)| (k, e.value)).collect())
    }

    pub fn get_multi_by_key_extended(&mut self, server_key: &str, keys: &[String]) -> Option<Vec<(String, Extended)>> {
        self.get_multi_impl(Some(server_key), keys, true)
    }

    /// php_memc_getMulti_impl(): no keys is an empty array (NOTFOUND); nothing found is an empty
    /// array too, an error false
    fn get_multi_impl(&mut self, server_key: Option<&str>, keys: &[String], extended: bool) -> Option<Vec<(String, Extended)>> {
        if keys.is_empty() {
            self.result_code = MEMCACHED_NOTFOUND;
            return Some(vec![]);
        }
        self.result_code = MEMCACHED_SUCCESS;
        let mut out = vec![];
        let ok = self.mget_apply(server_key, keys, extended, |_, item| {
            // a key given twice keeps its first place
            match out.iter_mut().find(|(k, _): &&mut (String, Extended)| *k == item.key) {
                Some(e) => e.1 = Extended { value: item.value, cas: item.cas, flags: item.flags },
                None => out.push((item.key, Extended { value: item.value, cas: item.cas, flags: item.flags })),
            }
            true
        });
        // nothing found and values PHP can't read still give an array
        if !ok && !matches!(self.result_code, MEMCACHED_NOTFOUND | MEMCACHED_SOME_ERRORS) {
            return None;
        }
        Some(out)
    }

    pub fn get_delayed(&mut self, keys: &[String], with_cas: bool) -> bool {
        self.mget_request(None, keys, with_cas)
    }

    pub fn get_delayed_by_key(&mut self, server_key: &str, keys: &[String], with_cas: bool) -> bool {
        self.mget_request(Some(server_key), keys, with_cas)
    }

    /// fetch(): php_memc_result_apply() with fetch_delay, stopped after one result
    pub fn fetch(&mut self) -> Option<FetchItem> {
        self.result_code = MEMCACHED_SUCCESS;
        let mut found = None;
        let status = self.result_apply(true, |_, item| {
            found = Some(item);
            false
        });
        self.result_code = status;
        if is_error(status) {
            return None;
        }
        found
    }

    /// fetchAll(): every result left
    pub fn fetch_all(&mut self) -> Option<Vec<FetchItem>> {
        self.result_code = MEMCACHED_SUCCESS;
        let mut items = vec![];
        let status = self.result_apply(false, |_, item| {
            items.push(item);
            true
        });
        self.result_code = status;
        if is_error(status) {
            return None;
        }
        Some(items)
    }

    /// php_memc_mget_apply() up to the results: memcached_mget(_by_key)() of the valid keys (with
    /// SUPPORT_CAS for `with_cas`); false where it failed
    fn mget_request(&mut self, server_key: Option<&str>, keys: &[String], with_cas: bool) -> bool {
        self.result_code = MEMCACHED_SUCCESS;
        // s_hash_to_keys(): only the length is checked
        let keys: Vec<&String> = keys.iter().filter(|k| !k.is_empty() && k.len() < 251).collect();
        if keys.is_empty() {
            self.result_code = MEMCACHED_BAD_KEY_PROVIDED;
            return false;
        }
        let support_cas = with_cas || self.flag(OPT_SUPPORT_CAS);
        let status = self.mget(server_key, &keys, support_cas);
        self.result_code = status;
        !is_error(status)
    }

    /// php_memc_mget_apply(): the request, then every result through `apply` (false: stop, the
    /// rest fetched away)
    fn mget_apply(&mut self, server_key: Option<&str>, keys: &[String], with_cas: bool, apply: impl FnMut(&mut Memc, FetchItem) -> bool) -> bool {
        if !self.mget_request(server_key, keys, with_cas) {
            return false;
        }
        let status = self.result_apply(false, apply);
        self.result_code = status;
        !is_error(status)
    }

    /// a turn of php_memc_result_apply(): memcached_fetch_result(), then s_memcached_result_to_zval()
    fn apply_step(&mut self, result: &mut McResult, status: &mut i32) -> Step {
        let (found, rc) = self.fetch_result(result);
        if is_error_loose(rc) {
            *status = rc;
        }
        if !found {
            return Step::Done;
        }
        match Self::result_to_value(&result.value, result.flags) {
            None => {
                *status = MEMCACHED_SOME_ERRORS;
                Step::Skip
            }
            Some(value) => Step::Item(FetchItem { key: String::from_utf8_lossy(&result.key).into_owned(), value, cas: result.cas, flags: (result.flags & MEMC_MASK_USER) >> 16 }),
        }
    }

    /// php_memc_result_apply(): the status (the error of memcached_fetch_result(), SOME_ERRORS for
    /// a value PHP couldn't read)
    fn result_apply(&mut self, fetch_delay: bool, mut apply: impl FnMut(&mut Memc, FetchItem) -> bool) -> i32 {
        let mut status = MEMCACHED_SUCCESS;
        let mut result = McResult::new();
        loop {
            match self.apply_step(&mut result, &mut status) {
                Step::Done => break,
                Step::Skip => continue,
                Step::Item(item) => {
                    if !apply(self, item) {
                        if !fetch_delay {
                            // make sure we clear our results
                            while self.fetch_result(&mut result).0 {}
                        }
                        break;
                    }
                }
            }
        }
        status
    }

    /// mget_by_key_real(): the replies still owed are read away, then the requests: over the text
    /// protocol "get(s) k1 k2 …" to every server of a key (connected for its first key), over the
    /// binary protocol GETKQ for every key and a NOOP to every server that got one
    fn mget(&mut self, group_key: Option<&str>, keys: &[&String], support_cas: bool) -> i32 {
        let rc = self.initialize_query();
        if failed(rc) {
            return rc;
        }
        if keys.is_empty() {
            return self.set_error(MEMCACHED_INVALID_ARGUMENTS, 0, Some("Numbers of keys provided was zero"), None, "get.cc:157");
        }
        // memcached_key_test() of every key
        for k in keys {
            if !self.key_test_set(k.as_bytes()) {
                return MEMCACHED_BAD_KEY_PROVIDED;
            }
        }
        let master = group_key.filter(|g| !g.is_empty()).map(|g| self.server_index(g.as_bytes()));
        // the non-block API pays here: the replies still owed are read away
        for x in 0..self.servers.len() {
            if self.servers[x].cursor > 0 {
                if self.flag(BEHAVIOR_NO_BLOCK) || self.buffering() {
                    self.io_write(x, b"", true);
                }
                while self.servers[x].cursor > 0 {
                    self.response_root(x, DEFAULT_COMMAND_SIZE);
                }
            }
        }
        if self.binary() {
            return self.simple_binary_mget(master, keys);
        }
        let get_command: &[u8] = if support_cas { b"gets" } else { b"get" };
        let prefix = self.prefix_key.clone();
        let mut rc = MEMCACHED_SUCCESS;
        let mut failures_occured_in_sending = false;
        let mut hosts_connected = 0;
        for key in keys {
            let x = master.unwrap_or_else(|| self.server_index(key.as_bytes()));
            if self.servers[x].cursor == 0 {
                rc = self.connect(x);
                if failed(rc) {
                    self.set_error(rc, 0, None, Some(x), "get.cc:233");
                    continue;
                }
                hosts_connected += 1;
                if !self.io_writev(x, &[get_command], false) {
                    failures_occured_in_sending = true;
                    continue;
                }
                self.servers[x].cursor += 1;
            }
            if !self.io_writev(x, &[b" ", prefix.as_bytes(), key.as_bytes()], false) {
                self.servers[x].cursor = 0;
                failures_occured_in_sending = true;
                continue;
            }
        }
        if hosts_connected == 0 {
            if failed(rc) {
                return rc;
            }
            return self.set_error(MEMCACHED_NO_SERVERS, 0, None, None, "get.cc:263");
        }
        let mut success_happened = false;
        for x in 0..self.servers.len() {
            if self.servers[x].cursor > 0 {
                if self.io_write(x, b"\r\n", true) {
                    success_happened = true;
                } else {
                    failures_occured_in_sending = true;
                }
            }
        }
        if failures_occured_in_sending && success_happened {
            return MEMCACHED_SOME_ERRORS;
        }
        if success_happened {
            return MEMCACHED_SUCCESS;
        }
        MEMCACHED_FAILURE
    }

    /// simple_binary_mget(): one reply owed by every server that got a key (the NOOP's); a single
    /// key is sent at once
    fn simple_binary_mget(&mut self, master: Option<usize>, keys: &[&String]) -> i32 {
        let mut rc = MEMCACHED_SUCCESS;
        let flush = keys.len() == 1;
        let prefix = self.prefix_key.clone();
        let prefetch = self.behavior(BEHAVIOR_IO_KEY_PREFETCH);
        for (x, key) in keys.iter().enumerate() {
            let i = master.unwrap_or_else(|| self.server_index(key.as_bytes()));
            if self.servers[i].cursor == 0 {
                rc = self.connect(i);
                if failed(rc) {
                    continue;
                }
            }
            let keylen = (prefix.len() + key.len()) as u16;
            let header = bin_header(0x0d, keylen, 0, keylen as u32, 0);
            if !self.io_writev(i, &[&header, prefix.as_bytes(), key.as_bytes()], flush) {
                self.servers[i].cursor = 0;
                rc = MEMCACHED_SOME_ERRORS;
                continue;
            }
            // we just want one pending response per server
            self.servers[i].cursor = 1;
            if x > 0 && x as i64 == prefetch && self.memcached_flush_buffers() != MEMCACHED_SUCCESS {
                rc = MEMCACHED_SOME_ERRORS;
            }
        }
        // a noop command to flush the buffers
        for x in 0..self.servers.len() {
            if self.servers[x].cursor > 0 && (!self.io_write(x, b"", true) || !self.io_write(x, &bin_header(0x0a, 0, 0, 0, 0), true)) {
                self.servers[x].cursor = 0;
                self.quit_server(x, true);
                rc = MEMCACHED_SOME_ERRORS;
            }
        }
        rc
    }

    pub fn set_multi(&mut self, items: &[(String, Vec<u8>)], expiration: i64) -> bool {
        let items: Vec<(String, Zval)> = items.iter().map(|(k, v)| (k.clone(), Zval::Str(v))).collect();
        self.set_multi_values(&items, expiration)
    }

    pub fn set_multi_values(&mut self, items: &[(String, Zval)], expiration: i64) -> bool {
        self.set_multi_impl(None, items, expiration)
    }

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

    pub fn set(&mut self, key: &str, value: &[u8], expiration: i64) -> bool {
        self.set_value(key, Zval::Str(value), expiration)
    }

    pub fn set_value(&mut self, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Set, key, Some(value), expiration).unwrap_or(false)
    }

    pub fn set_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(Some(server_key), StoreOp::Set, key, Some(value), expiration).unwrap_or(false)
    }

    pub fn add(&mut self, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Add, key, Some(value), expiration).unwrap_or(false)
    }

    pub fn add_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(Some(server_key), StoreOp::Add, key, Some(value), expiration).unwrap_or(false)
    }

    pub fn replace(&mut self, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Replace, key, Some(value), expiration).unwrap_or(false)
    }

    pub fn replace_by_key(&mut self, server_key: &str, key: &str, value: Zval, expiration: i64) -> bool {
        self.store_impl(Some(server_key), StoreOp::Replace, key, Some(value), expiration).unwrap_or(false)
    }

    pub fn append(&mut self, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(None, StoreOp::Append, key, Some(Zval::Str(value)), 0)
    }

    pub fn append_by_key(&mut self, server_key: &str, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(Some(server_key), StoreOp::Append, key, Some(Zval::Str(value)), 0)
    }

    pub fn prepend(&mut self, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(None, StoreOp::Prepend, key, Some(Zval::Str(value)), 0)
    }

    pub fn prepend_by_key(&mut self, server_key: &str, key: &str, value: &[u8]) -> Option<bool> {
        self.store_impl(Some(server_key), StoreOp::Prepend, key, Some(Zval::Str(value)), 0)
    }

    pub fn touch(&mut self, key: &str, expiration: i64) -> bool {
        self.store_impl(None, StoreOp::Touch, key, None, expiration).unwrap_or(false)
    }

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

    pub fn cas(&mut self, cas_token: u64, key: &str, value: Zval, expiration: i64) -> bool {
        self.cas_impl(None, cas_token, key, value, expiration)
    }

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
    /// server key goes by the key itself, as the C does); END is SUCCESS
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
        let mut server_key = server_key;
        let rc = loop {
            let mut rc = self.store(server_key, op, key, payload.as_ref(), expiration);
            if rc == MEMCACHED_END {
                rc = MEMCACHED_SUCCESS;
            }
            // s_should_retry_write()
            if is_error(rc) && !self.servers.is_empty() && retries > 0 {
                retries -= 1;
                server_key = None;
                continue;
            }
            break rc;
        };
        self.result_code = rc;
        !is_error(rc)
    }

    /// memcached_send() (set/add/replace/append/prepend/cas, by server key) and memcached_touch()
    fn store(&mut self, server_key: Option<&str>, op: StoreOp, key: &str, payload: Option<&(Vec<u8>, u32)>, expiration: i64) -> i32 {
        let rc = self.initialize_query();
        if failed(rc) {
            return rc;
        }
        if !self.key_test_set(key.as_bytes()) {
            return MEMCACHED_BAD_KEY_PROVIDED;
        }
        let index = self.server_index(server_key.unwrap_or(key).as_bytes());
        let Some((value, flags)) = payload else {
            return self.memcached_touch(index, key, expiration);
        };
        let flush = !(self.buffering() && op == StoreOp::Set);
        let reply = self.replying();
        // hashkit_encrypt() of the value, the flags as they are
        let encrypted;
        let value = match &self.encoding_key {
            Some((_, k)) => {
                if matches!(op, StoreOp::Append | StoreOp::Prepend) {
                    return self.set_error(MEMCACHED_NOT_SUPPORTED, 0, Some("Operation not allowed while encyrption is enabled"), None, "storage.cc:301");
                }
                encrypted = k.encrypt(value);
                &encrypted
            }
            None => value,
        };
        let prefix = self.prefix_key.clone();
        if self.binary() {
            // memcached_send_binary()
            let opcode = match (op, reply) {
                (StoreOp::Set, false) => 0x11,
                (StoreOp::Add, false) => 0x12,
                (StoreOp::Replace | StoreOp::Cas(_), false) => 0x13,
                (StoreOp::Append, false) => 0x19,
                (StoreOp::Prepend, false) => 0x1a,
                (StoreOp::Set, true) => 0x01,
                (StoreOp::Add, true) => 0x02,
                (StoreOp::Replace | StoreOp::Cas(_), true) => 0x03,
                (StoreOp::Append, true) => 0x0e,
                (StoreOp::Prepend, true) => 0x0f,
                (StoreOp::Touch, _) => unreachable!("touch has no value"),
            };
            let mut extras = vec![];
            if !matches!(op, StoreOp::Append | StoreOp::Prepend) {
                extras.extend_from_slice(&flags.to_be_bytes());
                extras.extend_from_slice(&(expiration as u32).to_be_bytes());
            }
            let cas = if let StoreOp::Cas(cas) = op { cas } else { 0 };
            let keylen = (prefix.len() + key.len()) as u16;
            let header = bin_header(opcode, keylen, extras.len() as u8, (keylen as usize + value.len() + extras.len()) as u32, cas);
            if self.vdo(index, &[&header, &extras, prefix.as_bytes(), key.as_bytes(), value], flush) != MEMCACHED_SUCCESS {
                return self.get_last_error_code();
            }
            if !flush {
                return MEMCACHED_BUFFERED;
            }
            // no reply always assumes success
            if !reply {
                return MEMCACHED_SUCCESS;
            }
            return self.response_root(index, 0);
        }
        // memcached_send_ascii()
        let verb: &[u8] = match op {
            StoreOp::Set => b"set ",
            StoreOp::Add => b"add ",
            StoreOp::Replace => b"replace ",
            StoreOp::Append => b"append ",
            StoreOp::Prepend => b"prepend ",
            StoreOp::Cas(_) => b"cas ",
            StoreOp::Touch => unreachable!("touch has no value"),
        };
        let cas = match op {
            StoreOp::Cas(cas) if cas != 0 => format!(" {cas}"),
            _ => String::new(),
        };
        let numbers = format!(" {flags} {expiration} {}", value.len());
        let noreply: &[u8] = if reply { b"" } else { b" noreply" };
        let rc = self.vdo(index, &[verb, prefix.as_bytes(), key.as_bytes(), numbers.as_bytes(), cas.as_bytes(), noreply, b"\r\n", value, b"\r\n"], flush);
        if !reply {
            return if success(rc) { MEMCACHED_SUCCESS } else { rc };
        }
        if !flush {
            return if success(rc) { MEMCACHED_BUFFERED } else { rc };
        }
        if rc == MEMCACHED_SUCCESS {
            let rc = self.response_root(index, DEFAULT_COMMAND_SIZE);
            if rc == MEMCACHED_STORED {
                return MEMCACHED_SUCCESS;
            }
            return rc;
        }
        rc
    }

    /// memcached_touch_by_key() after the key test
    fn memcached_touch(&mut self, index: usize, key: &str, expiration: i64) -> i32 {
        let prefix = self.prefix_key.clone();
        let rc = if self.binary() {
            let keylen = (prefix.len() + key.len()) as u16;
            let header = bin_header(0x1c, keylen, 4, keylen as u32 + 4, 0);
            match self.vdo(index, &[&header, &(expiration as u32).to_be_bytes(), prefix.as_bytes(), key.as_bytes()], true) {
                rc if failed(rc) => self.set_error(MEMCACHED_WRITE_FAILURE, 0, None, Some(index), "touch.cc:71"),
                rc => rc,
            }
        } else {
            let expiration = format!(" {expiration}");
            match self.vdo(index, &[b"touch ", prefix.as_bytes(), key.as_bytes(), expiration.as_bytes(), b"\r\n"], true) {
                rc if failed(rc) => self.set_error(MEMCACHED_WRITE_FAILURE, 0, None, Some(index), "touch.cc:41"),
                rc => rc,
            }
        };
        if failed(rc) {
            return self.set_error(rc, 0, Some("Error occcured while writing touch command to server"), Some(index), "touch.cc:109");
        }
        let rc = self.response_root(index, DEFAULT_COMMAND_SIZE);
        if rc == MEMCACHED_SUCCESS || rc == MEMCACHED_NOTFOUND {
            return rc;
        }
        self.set_error(rc, 0, Some("Error occcured while reading response"), Some(index), "touch.cc:120")
    }

    pub fn increment(&mut self, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64> {
        self.incr_decr(None, key, offset, initial, expiry, true)
    }

    pub fn decrement(&mut self, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64> {
        self.incr_decr(None, key, offset, initial, expiry, false)
    }

    pub fn increment_by_key(&mut self, server_key: &str, key: &str, offset: i64, initial: Option<i64>, expiry: i64) -> Option<i64> {
        self.incr_decr(Some(server_key), key, offset, initial, expiry, true)
    }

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

    /// increment_decrement_by_key() / _with_initial_by_key() with auto_response(): the result code
    /// and the value (UINT64_MAX without one: no reply, an error, or a reply that isn't a number)
    fn auto(&mut self, server_key: Option<&str>, key: &str, offset: u64, initial: Option<(u64, u32)>, incr: bool) -> (i32, u64) {
        let rc = self.initialize_query();
        if failed(rc) {
            return (rc, u64::MAX);
        }
        if self.encoding_key.is_some() {
            let rc = match initial {
                None => self.set_error(MEMCACHED_NOT_SUPPORTED, 0, Some("Operation not allowed while encyrption is enabled"), None, "auto.cc:131"),
                Some(_) => self.set_error(MEMCACHED_NOT_SUPPORTED, 0, Some("Operation not allowed while encryption is enabled"), None, "auto.cc:175"),
            };
            return (rc, u64::MAX);
        }
        if !self.key_test_set(key.as_bytes()) {
            return (MEMCACHED_BAD_KEY_PROVIDED, u64::MAX);
        }
        let index = self.server_index(server_key.unwrap_or(key).as_bytes());
        let reply = self.replying();
        let prefix = self.prefix_key.clone();
        let mut rc = if self.binary() {
            // binary_incr_decr(): MEMCACHED_EXPIRATION_NOT_ADD without an initial value
            let (initial, expiration) = initial.unwrap_or((0, 0xffff_ffff));
            let opcode = match (incr, reply) {
                (true, true) => 0x05,
                (false, true) => 0x06,
                (true, false) => 0x15,
                (false, false) => 0x16,
            };
            let mut extras = offset.to_be_bytes().to_vec();
            extras.extend_from_slice(&initial.to_be_bytes());
            extras.extend_from_slice(&expiration.to_be_bytes());
            let keylen = (prefix.len() + key.len()) as u16;
            let header = bin_header(opcode, keylen, 20, keylen as u32 + 20, 0);
            self.vdo(index, &[&header, &extras, prefix.as_bytes(), key.as_bytes()], true)
        } else {
            // text_incr_decr() (PHP takes an initial value only over the binary protocol)
            let verb: &[u8] = if incr { b"incr " } else { b"decr " };
            let offset = format!(" {offset}");
            let noreply: &[u8] = if reply { b"" } else { b" noreply" };
            self.vdo(index, &[verb, prefix.as_bytes(), key.as_bytes(), offset.as_bytes(), noreply, b"\r\n"], true)
        };
        // auto_response()
        if success(rc) {
            if !reply {
                return (rc, u64::MAX);
            }
            rc = self.response_root(index, SMALL_STRING_LEN);
        }
        if failed(rc) {
            return (rc, u64::MAX);
        }
        (rc, self.result.numeric)
    }

    /// getStats($type) (NO_BLOCK is turned off around it over the binary protocol)
    pub fn get_stats(&mut self, args: Option<&str>) -> Option<Vec<(String, Vec<(String, StatValue)>)>> {
        let orig_no_block = self.behavior(BEHAVIOR_NO_BLOCK);
        let orig_protocol = self.binary();
        if orig_no_block != 0 && orig_protocol {
            self.behavior_set(BEHAVIOR_NO_BLOCK, 0);
        }
        let mut out: Vec<(String, Vec<(String, StatValue)>)> = vec![];
        let status = self.stat_execute(args.unwrap_or(""), &mut out);
        if orig_no_block != 0 && orig_protocol {
            self.behavior_set(BEHAVIOR_NO_BLOCK, orig_no_block);
        }
        self.result_code = status;
        if is_error(status) {
            return None;
        }
        Some(out)
    }

    /// s_stat_execute_cb(): a stat of a server into its array
    fn stat_cb(&self, index: usize, key: &[u8], value: &[u8], out: &mut Vec<(String, Vec<(String, StatValue)>)>) {
        let s = &self.servers[index];
        let name = format!("{}:{}", s.host, s.port);
        let pos = match out.iter().position(|(n, _)| *n == name) {
            Some(p) => p,
            None => {
                out.push((name, vec![]));
                out.len() - 1
            }
        };
        let key = String::from_utf8_lossy(key).into_owned();
        let value = stat_value(value);
        let stats = &mut out[pos].1;
        match stats.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = value,
            None => stats.push((key, value)),
        }
    }

    /// memcached_stat_execute(): memcached_version() first (a failure is the last error's code),
    /// then the stats of every server (memcached_server_execute(): only INVALID_ARGUMENTS stops)
    fn stat_execute(&mut self, args: &str, out: &mut Vec<(String, Vec<(String, StatValue)>)>) -> i32 {
        if fatal(self.version()) {
            return self.get_last_error_code();
        }
        for x in 0..self.servers.len() {
            let rc = if self.binary() { self.binary_stats_fetch(x, args.as_bytes(), out) } else { self.ascii_stats_fetch(x, args.as_bytes(), out) };
            if rc == MEMCACHED_INVALID_ARGUMENTS {
                return rc;
            }
        }
        MEMCACHED_SUCCESS
    }

    /// binary_stats_fetch(): STAT, then the key/value replies up to the empty one
    fn binary_stats_fetch(&mut self, x: usize, args: &[u8], out: &mut Vec<(String, Vec<(String, StatValue)>)>) -> i32 {
        let header = bin_header(0x10, args.len() as u16, 0, args.len() as u32, 0);
        let rc = self.vdo(x, &[&header, args], true);
        if failed(rc) {
            return rc;
        }
        self.servers[x].cursor = self.servers[x].cursor.saturating_sub(1);
        loop {
            let rc = self.response_root(x, DEFAULT_COMMAND_SIZE);
            if rc == MEMCACHED_END {
                break;
            }
            if rc != MEMCACHED_SUCCESS {
                return rc;
            }
            // the C strings of the key and the value
            let buffer = std::mem::take(&mut self.buffer);
            let mut parts = buffer.splitn(2, |c| *c == 0);
            let key = parts.next().unwrap_or_default();
            let value = parts.next().unwrap_or_default();
            let value = value.split(|c| *c == 0).next().unwrap_or_default();
            self.stat_cb(x, key, value, out);
            self.buffer = buffer;
        }
        // memcached_response() decremented the counter
        self.servers[x].cursor = 0;
        MEMCACHED_SUCCESS
    }

    /// ascii_stats_fetch(): "stats <args>", the STAT lines up to END ("ERROR" is INVALID_ARGUMENTS)
    fn ascii_stats_fetch(&mut self, x: usize, args: &[u8], out: &mut Vec<(String, Vec<(String, StatValue)>)>) -> i32 {
        let mut rc = self.vdo(x, &[b"stats ", args, b"\r\n"], true);
        if success(rc) {
            loop {
                rc = self.response_root(x, DEFAULT_COMMAND_SIZE);
                if rc != MEMCACHED_STAT {
                    break;
                }
                let line = self.buffer.clone();
                let rest = &line[5.min(line.len())..];
                let key: Vec<u8> = rest.iter().take_while(|c| c.is_ascii_graphic()).copied().collect();
                let value: Vec<u8> = rest.get(key.len() + 1..).unwrap_or_default().iter().take_while(|c| !c.is_ascii_whitespace()).copied().collect();
                self.stat_cb(x, &key, &value, out);
            }
        }
        match rc {
            MEMCACHED_ERROR => MEMCACHED_INVALID_ARGUMENTS,
            MEMCACHED_END => MEMCACHED_SUCCESS,
            rc => rc,
        }
    }

    pub fn delete_multi(&mut self, keys: &[String]) -> Vec<(String, DeleteResult)> {
        self.delete_multi_impl(None, keys, 0)
    }

    pub fn delete_multi_time(&mut self, keys: &[String], time: i64) -> Vec<(String, DeleteResult)> {
        self.delete_multi_impl(None, keys, time)
    }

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

    pub fn delete(&mut self, key: &str) -> bool {
        self.delete_impl(None, key, 0)
    }

    pub fn delete_time(&mut self, key: &str, time: i64) -> bool {
        self.delete_impl(None, key, time)
    }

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

    /// memcached_delete_by_key(): BUFFERED while buffering, no reply read with OPT_NOREPLY
    fn delete_one(&mut self, server_key: Option<&str>, key: &str, time: i64) -> i32 {
        let rc = self.initialize_query();
        if fatal(rc) {
            return rc;
        }
        if !self.key_test_set(key.as_bytes()) {
            return MEMCACHED_BAD_KEY_PROVIDED;
        }
        if time != 0 {
            return self.set_error(MEMCACHED_INVALID_ARGUMENTS, 0, Some("Memcached server version does not allow expiration of deleted items"), None, "delete.cc:105");
        }
        let index = self.server_index(server_key.unwrap_or(key).as_bytes());
        let buffering = self.buffering();
        let reply = self.replying();
        let prefix = self.prefix_key.clone();
        let mut rc = if self.binary() {
            let keylen = (prefix.len() + key.len()) as u16;
            let header = bin_header(if reply { 0x04 } else { 0x14 }, keylen, 0, keylen as u32, 0);
            self.vdo(index, &[&header, prefix.as_bytes(), key.as_bytes()], !buffering)
        } else {
            let noreply: &[u8] = if reply { b"" } else { b" noreply" };
            self.vdo(index, &[b"delete ", prefix.as_bytes(), key.as_bytes(), noreply, b"\r\n"], !buffering)
        };
        if rc == MEMCACHED_SUCCESS {
            if buffering {
                rc = MEMCACHED_BUFFERED;
            } else if reply {
                rc = self.response_root(index, DEFAULT_COMMAND_SIZE);
                if rc == MEMCACHED_DELETED {
                    rc = MEMCACHED_SUCCESS;
                }
            }
        }
        rc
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
        if !self.key_test_set(server_key.as_bytes()) {
            self.result_code = MEMCACHED_BAD_KEY_PROVIDED;
            return None;
        }
        let s = &self.servers[self.server_index(server_key.as_bytes())];
        Some((s.host.clone(), s.port, 0))
    }

    /// getVersion(): memcached_version(), then "host:port" => "major.minor.micro" of every server
    /// (255.255.255 where it isn't known)
    pub fn get_version(&mut self) -> Option<Vec<(String, String)>> {
        let rc = self.version();
        self.result_code = rc;
        if is_error(rc) {
            return None;
        }
        let out = self.servers.iter().map(|s| (format!("{}:{}", s.host, s.port), format!("{}.{}.{}", s.version.0, s.version.1, s.version.2))).collect();
        Some(out)
    }

    /// memcached_version(): VERSION to every server whose version isn't known, then the replies
    /// of every server that owes some (SOME_ERRORS where one fails)
    fn version(&mut self) -> i32 {
        let rc = self.initialize_query();
        if failed(rc) {
            return rc;
        }
        let binary = self.binary();
        let mut success_count = 0;
        let mut errors_happened = false;
        for x in 0..self.servers.len() {
            // we only fetch the version once
            if self.servers[x].version.0 != u8::MAX {
                continue;
            }
            let rrc = if binary { self.vdo(x, &[&bin_header(0x0b, 0, 0, 0, 0)], true) } else { self.vdo(x, &[b"version\r\n"], true) };
            if failed(rrc) {
                errors_happened = true;
                if !binary {
                    self.set_error(rrc, 0, None, Some(x), "version.cc:40");
                }
                continue;
            }
            success_count += 1;
        }
        if success_count > 0 {
            // collect the returned items
            while let Some(x) = self.get_readable_server() {
                let rrc = self.response_root(x, if binary { 32 } else { SMALL_STRING_LEN });
                if failed(rrc) {
                    errors_happened = true;
                }
            }
        }
        if errors_happened {
            MEMCACHED_SOME_ERRORS
        } else {
            MEMCACHED_SUCCESS
        }
    }

    /// getAllKeys(): memcached_dump(), the keys "stats cachedump" lists on every server (the text
    /// protocol only: 64 slab classes from a first server of memcached 1.4.23 on, 200 before; the
    /// keys as stored, with the prefix); None is false
    pub fn get_all_keys(&mut self) -> Option<Vec<String>> {
        if let Err(rc) = self.begin_query() {
            self.result_code = rc;
            return None;
        }
        if self.binary() {
            self.set_error(MEMCACHED_NOT_SUPPORTED, 0, Some("Binary protocol is not supported for memcached_dump()"), None, "dump.cc:126");
            self.result_code = MEMCACHED_NOT_SUPPORTED;
            return None;
        }
        self.version();
        // the slab classes of every server
        let slabs: Vec<u32> = self.servers.iter().map(|s| if s.version != (u8::MAX, u8::MAX, u8::MAX) && s.version >= (1, 4, 23) { 64 } else { 200 }).collect();
        let mut keys = vec![];
        let rc = 'dump: {
            for x in 0..slabs.iter().copied().max().unwrap_or(0) {
                // the request to every server, then the replies
                let request = format!("stats cachedump {x} 0\r\n");
                for index in (0..self.servers.len()).filter(|i| x < slabs[*i]) {
                    let rc = self.vdo(index, &[request.as_bytes()], true);
                    if failed(rc) {
                        break 'dump rc;
                    }
                }
                while let Some(index) = self.get_readable_server() {
                    match self.response_root(index, DEFAULT_COMMAND_SIZE) {
                        MEMCACHED_ITEM => {
                            let rest = &self.buffer[5.min(self.buffer.len())..];
                            let key: Vec<u8> = rest.iter().take_while(|c| c.is_ascii_graphic()).copied().collect();
                            keys.push(String::from_utf8_lossy(&key).into_owned());
                        }
                        MEMCACHED_END => {}
                        // a slab class past the server's
                        MEMCACHED_CLIENT_ERROR if self.buffer.starts_with(b"CLIENT_ERROR Illegal slab id") => self.last_error = None,
                        rc => break 'dump rc,
                    }
                }
            }
            MEMCACHED_SUCCESS
        };
        // PHP ignores SERVER_ERROR and CLIENT_ERROR: the keys so far
        if rc == MEMCACHED_SERVER_ERROR || rc == MEMCACHED_CLIENT_ERROR {
            return Some(keys);
        }
        self.result_code = rc;
        if is_error(rc) {
            return None;
        }
        Some(keys)
    }

    /// quit(): memcached_quit()
    pub fn quit(&mut self) -> bool {
        self.memcached_quit();
        true
    }

    /// flush($delay): memcached_flush() of every server
    pub fn flush(&mut self, delay: u32) -> bool {
        self.result_code = MEMCACHED_SUCCESS;
        let rc = self.initialize_query();
        let rc = if failed(rc) {
            rc
        } else if self.binary() {
            self.flush_binary(delay)
        } else {
            self.flush_textual(delay)
        };
        self.result_code = rc;
        !is_error(rc)
    }

    /// memcached_flush_binary(): FLUSH (FLUSHQ without replies) to every server, then the replies
    fn flush_binary(&mut self, delay: u32) -> i32 {
        let reply = self.replying();
        let mut rc = MEMCACHED_SUCCESS;
        for x in 0..self.servers.len() {
            let header = bin_header(if reply { 0x08 } else { 0x18 }, 0, 4, 4, 0);
            let rrc = self.vdo(x, &[&header, &delay.to_be_bytes()], true);
            if failed(rrc) {
                // (the C records rrc where no error was recorded: vdo() always records one)
                self.quit_server(x, true);
                rc = MEMCACHED_SOME_ERRORS;
            }
        }
        for x in 0..self.servers.len() {
            if self.servers[x].cursor > 0 {
                self.response_root(x, 0);
            }
        }
        rc
    }

    /// memcached_flush_textual(): "flush_all [delay][ noreply]" to every server, one after the other
    fn flush_textual(&mut self, delay: u32) -> i32 {
        let reply = self.replying();
        let mut rc = MEMCACHED_SUCCESS;
        // "flush_all " and the expiration (nothing without one), then " noreply"
        let command = if delay > 0 { format!("flush_all {delay}") } else { "flush_all ".to_string() };
        for x in 0..self.servers.len() {
            let noreply: &[u8] = if reply { b"" } else { b" noreply" };
            let mut rrc = self.vdo(x, &[command.as_bytes(), noreply, b"\r\n"], true);
            if success(rrc) && reply {
                rrc = self.response_root(x, DEFAULT_COMMAND_SIZE);
            }
            if failed(rrc) {
                // (the C records rrc where no error was recorded: the failures here record theirs)
                rc = MEMCACHED_SOME_ERRORS;
            }
        }
        rc
    }
}

impl Drop for Memc {
    /// memcached_free() of an instance that isn't persistent: memcached_quit()
    fn drop(&mut self) {
        if self.persistent_id.is_none() {
            self.memcached_quit();
        }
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

// ---- the protocols ----

/// a binary request header (protocol_binary_request_header): magic, opcode, key length, extras
/// length, the total body length and the CAS
fn bin_header(opcode: u8, keylen: u16, extlen: u8, bodylen: u32, cas: u64) -> [u8; 24] {
    let mut h = [0u8; 24];
    h[0] = 0x80;
    h[1] = opcode;
    h[2..4].copy_from_slice(&keylen.to_be_bytes());
    h[4] = extlen;
    h[8..12].copy_from_slice(&bodylen.to_be_bytes());
    h[16..24].copy_from_slice(&cas.to_be_bytes());
    h
}

/// strtol(): leading spaces, a sign, the digits; the value, the offset of the end (0 without
/// digits) and whether errno is set (ERANGE, or EINVAL without digits as on macOS)
fn c_strtol(v: &[u8]) -> (i64, usize, bool) {
    let mut i = 0;
    while i < v.len() && matches!(v[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let neg = i < v.len() && v[i] == b'-';
    if i < v.len() && (v[i] == b'-' || v[i] == b'+') {
        i += 1;
    }
    let start = i;
    let mut n: i64 = 0;
    let mut range = false;
    while i < v.len() && v[i].is_ascii_digit() {
        match n.checked_mul(10).and_then(|n| n.checked_add((v[i] - b'0') as i64)) {
            Some(m) => n = m,
            None => range = true,
        }
        i += 1;
    }
    if i == start {
        return (0, 0, true);
    }
    if range {
        return (if neg { i64::MIN } else { i64::MAX }, i, true);
    }
    (if neg { -n } else { n }, i, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_ketama_continuum() {
        let mut m = Memcached::new(None);
        m.set_option(OPT_LIBKETAMA_COMPATIBLE, OptValue::Bool(true));
        m.add_servers(&[("10.0.0.1".into(), 11211, 0), ("10.0.0.2".into(), 11212, 0)]);
        let continuum = m.lock().continuum.clone();
        assert_eq!(continuum.len(), 320);
        assert!(continuum.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(m.get_option(OPT_DISTRIBUTION), OptValue::Int(5));
        assert_eq!(m.get_option(OPT_HASH), OptValue::Int(1));
    }

    #[test]
    fn payload_flags() {
        let m = Memcached::new(None);
        assert_eq!(m.debug_payload(b"abc"), (b"abc".to_vec(), 0));
        let big = b"abcdefgh".repeat(400);
        let (p, flags) = m.debug_payload(&big);
        assert_eq!(flags, (MEMC_VAL_COMPRESSED | MEMC_VAL_COMPRESSION_FASTLZ) << 4);
        assert_eq!(Memc::result_to_value(&p, flags), Some(Value::Str(big)));
        assert_eq!(Memc::result_to_value(b"1.5", 2), Some(Value::Double(1.5)));
        assert_eq!(Memc::result_to_value(b"", 3), Some(Value::Bool(false)));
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

    #[test]
    fn persistent_shares_the_instance() {
        let mut a = Memcached::new(Some("rust-unit-shared"));
        a.add_server("127.0.0.1", 1, 0);
        let b = Memcached::new(Some("rust-unit-shared"));
        assert!(a.is_pristine() && !b.is_pristine());
        assert_eq!(b.get_server_list().len(), 1);
        assert!(!Memcached::new(Some("")).is_persistent());
    }
}
