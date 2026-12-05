//! Masterminds\HTML5\Parser\InputStream (interface, deprecated since masterminds/html5 2.4)

/// An iterator over the bytes of the input with the lookups the old Tokenizer used.
pub trait InputStream {
    fn current_line(&self) -> usize;
    fn column_offset(&self) -> usize;
    fn remaining_chars(&mut self) -> Vec<u8>;
    fn chars_until(&mut self, bytes: &[u8], max: Option<usize>) -> Option<Vec<u8>>;
    fn chars_while(&mut self, bytes: &[u8], max: Option<usize>) -> Option<Vec<u8>>;
    fn unconsume(&mut self, how_many: usize);
    fn peek(&self) -> Option<u8>;
}
