//! `SilverStripe\Config\Exceptions\YamlTransformException` – a YAML config file that can't be loaded

/// `YamlTransformException` with its message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YamlTransformException(pub String);

impl std::fmt::Display for YamlTransformException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for YamlTransformException {}

impl From<YamlTransformException> for String {
    fn from(e: YamlTransformException) -> String {
        e.0
    }
}
