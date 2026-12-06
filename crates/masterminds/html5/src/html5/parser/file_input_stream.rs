//! `Masterminds\HTML5\Parser\FileInputStream` (deprecated since masterminds/html5 2.4)

use super::string_input_stream::StringInputStream;

/// FileInputStream::__construct(): a StringInputStream over the file's contents
pub fn new(path: &str, encoding: &str) -> std::io::Result<StringInputStream> {
    let content = std::fs::read(path)?;
    Ok(StringInputStream::new(&content, encoding))
}
