//! `Symfony\Component\Cache\Marshaller\DefaultMarshaller` (serialize(), igbinary_serialize() when asked
//! for; values of either read back, as the igbinary extension of the reference install does), and
//! `CacheValue`, what the pools need of the caller's PHP values.

/// the PHP values a pool stores: serialize()/unserialize() and the two values unmarshall() knows
pub trait CacheValue: Clone {
    /// serialize($value) (None: it throws, e.g. a Closure)
    fn serialize(&self) -> Option<Vec<u8>>;
    /// unserialize($value) (None: false)
    fn unserialize(bytes: &[u8]) -> Option<Self>;
    /// The PHP `null`.
    fn null() -> Self;
    /// The PHP `false`.
    fn php_false() -> Self;
    /// a PHP string
    fn from_php_string(s: &str) -> Self;
    /// (string) $value
    fn to_php_string(&self) -> String;
    /// CacheItem::unpack(): the value and the metadata of a ValueWrapper (an item saved with metadata)
    fn unpack(self) -> (Self, crate::cache_item::Metadata) {
        (self, Default::default())
    }
}

/// igbinary_serialize(null) (the igbinary extension is loaded in the reference install)
const IGBINARY_NULL: &[u8] = b"\x00\x00\x00\x02\x00";

/// `DefaultMarshaller`: serializes values for the storage and unserializes them back.
#[derive(Clone, Debug, Default)]
pub struct DefaultMarshaller {
    /// `$useIgbinarySerialize`
    pub use_igbinary_serialize: bool,
    /// `$throwOnSerializationFailure`: a value that cannot be serialized is an error instead of a failed id.
    pub throw_on_serialization_failure: bool,
}

impl DefaultMarshaller {
    /// A marshaller with `serialize()` that does not throw on failure.
    pub fn new() -> DefaultMarshaller {
        DefaultMarshaller::default()
    }

    /// marshall($values, &$failed): Err is the ValueError thrown with throwOnSerializationFailure
    pub fn marshall<V: CacheValue>(&self, values: &[(String, V)], failed: &mut Vec<String>) -> Result<Vec<(String, Vec<u8>)>, String> {
        failed.clear();
        let mut serialized = vec![];
        for (id, value) in values {
            let bytes = match value.serialize() {
                Some(s) if self.use_igbinary_serialize => php_igbinary::igbinary_serialize(&s).ok(),
                s => s,
            };
            match bytes {
                Some(s) => serialized.push((id.clone(), s)),
                None if self.throw_on_serialization_failure => return Err(format!("Serialization of \"{id}\" is not allowed")),
                None => failed.push(id.clone()),
            }
        }
        Ok(serialized)
    }

    /// unmarshall($value): Err is the exception it throws
    pub fn unmarshall<V: CacheValue>(&self, value: &[u8]) -> Result<V, String> {
        if value == b"b:0;" {
            return Ok(V::php_false());
        }
        if value == b"N;" {
            return Ok(V::null());
        }
        if value == IGBINARY_NULL {
            return Ok(V::null());
        }
        if value.get(1).copied().unwrap_or(b':') == b':' {
            if let Some(v) = V::unserialize(value) {
                return Ok(v);
            }
        } else if let Some(v) = php_igbinary::igbinary_unserialize(value).ok().and_then(|s| V::unserialize(&s)) {
            // igbinary_unserialize(): null (a failure) is no value
            return Ok(v);
        }
        Err("Failed to unserialize values.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a value as its serialize()
    #[derive(Clone, Debug, PartialEq)]
    struct S(Vec<u8>);
    impl CacheValue for S {
        fn serialize(&self) -> Option<Vec<u8>> {
            Some(self.0.clone())
        }
        fn unserialize(b: &[u8]) -> Option<Self> {
            Some(S(b.to_vec()))
        }
        fn null() -> Self {
            S(b"N;".to_vec())
        }
        fn php_false() -> Self {
            S(b"b:0;".to_vec())
        }
        fn from_php_string(s: &str) -> Self {
            S(format!("s:{}:\"{s}\";", s.len()).into_bytes())
        }
        fn to_php_string(&self) -> String {
            String::from_utf8_lossy(&self.0).into_owned()
        }
    }

    #[test]
    fn igbinary() {
        let v = S(b"a:2:{i:0;s:3:\"Foo\";s:1:\"a\";s:3:\"Foo\";}".to_vec());
        let m = DefaultMarshaller { use_igbinary_serialize: true, ..Default::default() };
        let mut failed = vec![];
        let out = m.marshall(&[("k".to_string(), v.clone())], &mut failed).unwrap();
        // igbinary_serialize(['Foo', 'a' => 'Foo']) of PHP
        assert_eq!(out[0].1, b"\x00\x00\x00\x02\x14\x02\x06\x00\x11\x03Foo\x11\x01a\x0e\x00");
        // either format reads back, whatever the marshaller writes
        assert_eq!(DefaultMarshaller::new().unmarshall::<S>(&out[0].1).unwrap(), v);
        assert_eq!(m.unmarshall::<S>(&v.0).unwrap(), v);
        assert_eq!(m.unmarshall::<S>(b"\x00\x00\x00\x02\x00").unwrap(), S::null());
        assert_eq!(m.unmarshall::<S>(b"\x00\x00\x00\x02\x14").err().as_deref(), Some("Failed to unserialize values."));
    }
}
