//! `Masterminds\HTML5\Parser\InputStream` (interface, deprecated since masterminds/html5 2.4)

/// An iterator over the bytes of the input with the lookups the old Tokenizer used.
pub trait InputStream {
    /// InputStream::currentLine().
    fn current_line(&self) -> usize;
    /// InputStream::columnOffset().
    fn column_offset(&self) -> usize;
    /// InputStream::remainingChars().
    fn remaining_chars(&mut self) -> Vec<u8>;
    /// InputStream::charsUntil().
    fn chars_until(&mut self, bytes: &[u8], max: Option<usize>) -> Option<Vec<u8>>;
    /// InputStream::charsWhile().
    fn chars_while(&mut self, bytes: &[u8], max: Option<usize>) -> Option<Vec<u8>>;
    /// InputStream::unconsume().
    fn unconsume(&mut self, how_many: usize);
    /// InputStream::peek().
    fn peek(&self) -> Option<u8>;
}
