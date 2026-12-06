//! `Masterminds\HTML5\Parser\Scanner`: the byte scanner the Tokenizer reads from.

use super::utf8_utils;

/// `Scanner::CHARS_HEX`.
pub const CHARS_HEX: &[u8] = b"abcdefABCDEF01234567890";
/// `Scanner::CHARS_ALNUM`.
pub const CHARS_ALNUM: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ01234567890";
/// `Scanner::CHARS_ALPHA`.
pub const CHARS_ALPHA: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// `Masterminds\HTML5\Parser\Scanner`.
pub struct Scanner {
    data: Vec<u8>,
    char: usize,
    eof: usize,
    pos_char: usize,
    pos_line: usize,
    pos_column: usize,
    /// Scanner::$errors (UTF8Utils::checkForIllegalCodepoints())
    pub errors: Vec<String>,
}

impl Scanner {
    /// Scanner::__construct($data, $encoding)
    pub fn new(data: &[u8], encoding: &str) -> Self {
        let data = utf8_utils::convert_to_utf8(data, encoding);
        let errors = utf8_utils::check_for_illegal_codepoints(&data);
        let data = replace_linefeeds(&data);
        let eof = data.len();
        Scanner { data, char: 0, eof, pos_char: 0, pos_line: 1, pos_column: 0, errors }
    }

    /// Scanner::sequenceMatches()
    pub fn sequence_matches(&self, sequence: &[u8], case_sensitive: bool) -> bool {
        let start = self.char.min(self.eof);
        let end = (self.char + sequence.len()).min(self.eof);
        let portion = &self.data[start..end];
        if case_sensitive { portion == sequence } else { portion.eq_ignore_ascii_case(sequence) }
    }

    /// Scanner::position().
    pub fn position(&self) -> usize {
        self.char
    }

    /// Scanner::peek(): the next byte without moving, None (PHP false) at EOF
    pub fn peek(&self) -> Option<u8> {
        if self.char + 1 < self.eof { Some(self.data[self.char + 1]) } else { None }
    }

    /// Scanner::next(): moves one byte forward and returns it
    pub fn next(&mut self) -> Option<u8> {
        self.char += 1;
        self.current()
    }

    /// Scanner::current(): the current byte, `None` at EOF.
    pub fn current(&self) -> Option<u8> {
        if self.char < self.eof { Some(self.data[self.char]) } else { None }
    }

    /// Scanner::consume().
    pub fn consume(&mut self, count: usize) {
        self.char += count;
    }

    /// Scanner::unconsume().
    pub fn unconsume(&mut self, how_many: usize) {
        if self.char >= how_many {
            self.char -= how_many;
        }
    }

    /// Scanner::getHex().
    pub fn get_hex(&mut self) -> Option<Vec<u8>> {
        self.do_chars_while(CHARS_HEX)
    }

    /// Scanner::getAsciiAlpha().
    pub fn get_ascii_alpha(&mut self) -> Option<Vec<u8>> {
        self.do_chars_while(CHARS_ALPHA)
    }

    /// Scanner::getAsciiAlphaNum().
    pub fn get_ascii_alpha_num(&mut self) -> Option<Vec<u8>> {
        self.do_chars_while(CHARS_ALNUM)
    }

    /// Scanner::getNumeric().
    pub fn get_numeric(&mut self) -> Option<Vec<u8>> {
        self.do_chars_while(b"0123456789")
    }

    /// Scanner::whitespace(): number of skipped whitespace bytes, None at EOF
    pub fn whitespace(&mut self) -> Option<usize> {
        if self.char >= self.eof {
            return None;
        }
        let len = self.data[self.char..].iter().take_while(|b| matches!(b, b'\n' | b'\t' | 0x0C | b' ')).count();
        self.char += len;
        Some(len)
    }

    /// Scanner::currentLine()
    pub fn current_line(&mut self) -> usize {
        if self.eof == 0 || self.char == 0 {
            return 1;
        }
        self.advance_position(self.char.min(self.eof));
        self.pos_line
    }

    fn advance_position(&mut self, offset: usize) {
        if offset < self.pos_char {
            self.pos_char = 0;
            self.pos_line = 1;
            self.pos_column = 0;
        }
        let end = offset.min(self.eof);
        let start = self.pos_char.min(end);
        let segment = &self.data[start..end];
        self.pos_char = offset;
        match segment.iter().rposition(|&b| b == b'\n') {
            None => self.pos_column += utf8_utils::count_chars(segment),
            Some(last) => {
                self.pos_line += segment.iter().filter(|&&b| b == b'\n').count();
                self.pos_column = utf8_utils::count_chars(&segment[last + 1..]);
            }
        }
    }

    /// Scanner::charsUntil().
    pub fn chars_until(&mut self, mask: &[u8]) -> Option<Vec<u8>> {
        self.do_chars_until(mask)
    }

    /// Scanner::charsWhile().
    pub fn chars_while(&mut self, mask: &[u8]) -> Option<Vec<u8>> {
        self.do_chars_while(mask)
    }

    /// Scanner::columnOffset()
    pub fn column_offset(&mut self) -> usize {
        if self.char == 0 {
            return 0;
        }
        self.advance_position(self.char);
        self.pos_column
    }

    /// Scanner::remainingChars(): the rest of the data; moves to EOF
    pub fn remaining_chars(&mut self) -> Vec<u8> {
        if self.char < self.eof {
            let data = self.data[self.char..].to_vec();
            self.char = self.eof;
            return data;
        }
        vec![]
    }

    fn do_chars_until(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        if self.char >= self.eof {
            return None;
        }
        let len = self.data[self.char..].iter().take_while(|b| !bytes.contains(b)).count();
        let s = self.data[self.char..self.char + len].to_vec();
        self.char += len;
        Some(s)
    }

    fn do_chars_while(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        if self.char >= self.eof {
            return None;
        }
        let len = self.data[self.char..].iter().take_while(|b| bytes.contains(b)).count();
        let s = self.data[self.char..self.char + len].to_vec();
        self.char += len;
        Some(s)
    }
}

/// replaceLinefeeds(): strtr() with "\0" => U+FFFD, "\r\n" => "\n", "\r" => "\n"
pub(crate) fn replace_linefeeds(bytes: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            0 => data.extend_from_slice(utf8_utils::FFFD.as_bytes()),
            b'\r' => {
                data.push(b'\n');
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
            }
            c => data.push(c),
        }
        i += 1;
    }
    data
}
