//! `Masterminds\HTML5\Parser\StringInputStream` (deprecated since masterminds/html5 2.4)

use super::input_stream::InputStream;
use super::scanner::replace_linefeeds;
use super::utf8_utils;

/// `Masterminds\HTML5\Parser\StringInputStream`.
pub struct StringInputStream {
    data: Vec<u8>,
    char: usize,
    eof: usize,
    /// StringInputStream::$errors (UTF8Utils::checkForIllegalCodepoints()).
    pub errors: Vec<String>,
}

impl StringInputStream {
    /// StringInputStream::__construct($data, $encoding).
    pub fn new(data: &[u8], encoding: &str) -> Self {
        let data = utf8_utils::convert_to_utf8(data, encoding);
        let errors = utf8_utils::check_for_illegal_codepoints(&data);
        let data = replace_linefeeds(&data);
        let eof = data.len();
        StringInputStream { data, char: 0, eof, errors }
    }

    /// __toString()
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// StringInputStream::getCurrentLine().
    pub fn get_current_line(&self) -> usize {
        self.current_line()
    }

    /// StringInputStream::getColumnOffset().
    pub fn get_column_offset(&self) -> usize {
        self.column_offset()
    }

    /// Iterator::current()
    pub fn current(&self) -> Option<u8> {
        self.data.get(self.char).copied()
    }

    /// Iterator::next()
    pub fn next(&mut self) {
        self.char += 1;
    }

    /// Iterator::rewind().
    pub fn rewind(&mut self) {
        self.char = 0;
    }

    /// Iterator::valid().
    pub fn valid(&self) -> bool {
        self.char < self.eof
    }

    /// Iterator::key().
    pub fn key(&self) -> usize {
        self.char
    }

    fn span(&mut self, bytes: &[u8], max: Option<usize>, inside: bool) -> Option<Vec<u8>> {
        if self.char >= self.eof {
            return None;
        }
        let rest = &self.data[self.char..];
        let limit = max.unwrap_or(rest.len()).min(rest.len());
        let len = rest[..limit].iter().take_while(|b| bytes.contains(b) == inside).count();
        let s = rest[..len].to_vec();
        self.char += len;
        Some(s)
    }
}

impl InputStream for StringInputStream {
    fn current_line(&self) -> usize {
        if self.eof == 0 || self.char == 0 {
            return 1;
        }
        self.data[..self.char.min(self.eof)].iter().filter(|&&b| b == b'\n').count() + 1
    }

    fn column_offset(&self) -> usize {
        if self.char == 0 {
            return 0;
        }
        let before = &self.data[..(self.char - 1).min(self.eof)];
        match before.iter().rposition(|&b| b == b'\n') {
            Some(last) => utf8_utils::count_chars(&self.data[last + 1..self.char.min(self.eof)]),
            None => utf8_utils::count_chars(&self.data[..self.char.min(self.eof)]),
        }
    }

    fn remaining_chars(&mut self) -> Vec<u8> {
        if self.char < self.eof {
            let data = self.data[self.char..].to_vec();
            self.char = self.eof;
            return data;
        }
        vec![]
    }

    fn chars_until(&mut self, bytes: &[u8], max: Option<usize>) -> Option<Vec<u8>> {
        self.span(bytes, max, false)
    }

    fn chars_while(&mut self, bytes: &[u8], max: Option<usize>) -> Option<Vec<u8>> {
        self.span(bytes, max, true)
    }

    fn unconsume(&mut self, how_many: usize) {
        if self.char >= how_many {
            self.char -= how_many;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.char + 1).copied()
    }
}
