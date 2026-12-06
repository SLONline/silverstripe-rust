//! `Masterminds\HTML5\Exception`

/// The base exception of the HTML5 library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception(pub String);

impl std::fmt::Display for Exception {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Exception {}
