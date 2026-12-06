//! `Symfony\Component\Cache\CacheItem`

use std::time::{SystemTime, UNIX_EPOCH};

/// ItemInterface::RESERVED_CHARACTERS
pub const RESERVED_CHARACTERS: &str = "{}()/\\@:";

/// microtime(true)
pub fn microtime() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

/// CacheItem::METADATA_EXPIRY_OFFSET (the pre-6.1 wrapper)
pub const METADATA_EXPIRY_OFFSET: i64 = 1527506807;
/// ValueWrapper::EXPIRY_OFFSET
pub const WRAPPER_EXPIRY_OFFSET: i64 = 1648206727;
const INT32_MAX: i64 = 2147483647;

/// getMetadata(): what an item was saved with (`['expiry' => …, 'ctime' => …, 'tags' => […]]`)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metadata {
    /// The expiry time (a Unix timestamp), if the item expires.
    pub expiry: Option<i64>,
    /// The time it took to compute the value, in milliseconds.
    pub ctime: Option<i64>,
    /// `$tag => $tag`
    pub tags: Option<Vec<String>>,
}

impl Metadata {
    /// ValueWrapper::__unserialize(): the metadata of its first key (`pack('Vn', …)`, bit 0x80 of byte 4 for
    /// tags) and `rest`, the tags
    pub fn from_wrapper(pack: &[u8], rest: Vec<String>) -> Option<Metadata> {
        if pack.len() < 6 {
            return None;
        }
        let has_tags = pack[4] & 0x80 != 0;
        let expiry = u32::from_le_bytes([pack[0], pack[1], pack[2], pack[3]]) as i64;
        let c = u16::from_be_bytes([pack[4] & 0x7f, pack[5]]) as i64;
        let ctime = (((0x4000 | c) << 16) >> (0x1f & c)) - 1;
        Some(Metadata {
            expiry: (expiry != INT32_MAX).then_some(expiry + WRAPPER_EXPIRY_OFFSET),
            ctime: (ctime != 0).then_some(ctime),
            tags: has_tags.then_some(rest),
        })
    }

    /// the pre-6.1 one-item array: `unpack('Vexpiry/Nctime', substr($k, 1, -1))` of its 10-byte key
    pub fn from_bc_key(k: &[u8]) -> Option<Metadata> {
        if k.len() != 10 || k[0] != 0x9D || k[5] != 0 || k[9] != 0x5F {
            return None;
        }
        let expiry = u32::from_le_bytes([k[1], k[2], k[3], k[4]]) as i64 + METADATA_EXPIRY_OFFSET;
        let ctime = u32::from_be_bytes([k[5], k[6], k[7], k[8]]) as i64;
        Some(Metadata { expiry: Some(expiry), ctime: Some(ctime), tags: None })
    }
}

/// CacheItem
#[derive(Clone, Debug, PartialEq)]
pub struct CacheItem<V> {
    /// The key of the item.
    pub key: String,
    /// The value (`None` for a miss or `null`).
    pub value: Option<V>,
    /// Whether the item was found in the pool.
    pub is_hit: bool,
    /// The expiry time as a Unix timestamp with microseconds (`None`: never expires).
    pub expiry: Option<f64>,
    /// `$metadata`
    pub metadata: Metadata,
    /// `$isTaggable`: false in the pools here (none is tag-aware)
    pub is_taggable: bool,
}

impl<V: Clone> CacheItem<V> {
    /// `getKey()`.
    pub fn get_key(&self) -> &str {
        &self.key
    }

    /// get()
    pub fn get(&self) -> Option<V> {
        self.value.clone()
    }

    /// `isHit()`.
    pub fn is_hit(&self) -> bool {
        self.is_hit
    }

    /// set($value)
    pub fn set(&mut self, value: Option<V>) -> &mut Self {
        self.value = value;
        self
    }

    /// expiresAfter($time) with an int (None: the pool's default lifetime)
    pub fn expires_after(&mut self, time: Option<i64>) -> &mut Self {
        self.expiry = time.map(|t| t as f64 + microtime());
        self
    }

    /// getMetadata()
    pub fn get_metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// tag($tags): a LogicException from a pool that is not tag-aware
    pub fn tag(&mut self, _tags: &[&str]) -> Result<&mut Self, String> {
        if !self.is_taggable {
            return Err(format!("Cache item \"{}\" comes from a non tag-aware pool: you cannot tag it.", self.key));
        }
        Ok(self)
    }

    /// pack(): no new metadata on items saved through PSR-16, the value is stored as it is
    pub fn pack(&self) -> Option<V> {
        self.value.clone()
    }

    /// validateKey($key)
    pub fn validate_key(key: &str) -> Result<&str, String> {
        if key.is_empty() {
            return Err("Cache key length must be greater than zero.".into());
        }
        if key.contains(|c| RESERVED_CHARACTERS.contains(c)) {
            return Err(format!("Cache key \"{key}\" contains reserved characters \"{RESERVED_CHARACTERS}\"."));
        }
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ValueWrapper::__serialize() of PHP: `['expiry' => 1700000000, 'ctime' => 25]`, `[]`, tags
    #[test]
    fn wrapper_metadata() {
        assert_eq!(Metadata::from_wrapper(&[0x79, 0x4d, 0x16, 0x03, 0x68, 0x1a], vec![]), Some(Metadata { expiry: Some(1700000000), ctime: Some(25), tags: None }));
        assert_eq!(Metadata::from_wrapper(&[0xff, 0xff, 0xff, 0x7f, 0x40, 0x1e], vec![]), Some(Metadata::default()));
        assert_eq!(Metadata::from_wrapper(&[0xff, 0xff, 0xff, 0x7f, 0xc0, 0x1e], vec!["a".into()]).unwrap().tags, Some(vec!["a".into()]));
    }
}
