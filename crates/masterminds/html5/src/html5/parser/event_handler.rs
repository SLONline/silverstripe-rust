//! Masterminds\HTML5\Parser\EventHandler (interface)

pub const DOCTYPE_NONE: i32 = 0;
pub const DOCTYPE_PUBLIC: i32 = 1;
pub const DOCTYPE_SYSTEM: i32 = 2;

/// Receives the Tokenizer's events (the DOMTreeBuilder builds a DOM from them).
pub trait EventHandler {
    /// A doctype declaration. `id_type` is one of DOCTYPE_*.
    fn doctype(&mut self, name: &str, id_type: i32, id: Option<&str>, quirks: bool);

    /// A start tag. Attributes keep their order; a value of None is an attribute without value.
    /// Returns the Elements text mode flags for the element (TEXT_RAW, TEXT_RCDATA, ...).
    fn start_tag(&mut self, name: &str, attributes: Vec<(String, Option<String>)>, self_closing: bool) -> u32;

    fn end_tag(&mut self, name: &str);

    fn comment(&mut self, cdata: &str);

    fn text(&mut self, cdata: &str);

    fn eof(&mut self);

    fn parse_error(&mut self, msg: &str, line: usize, col: usize);

    fn cdata(&mut self, data: &str);

    fn processing_instruction(&mut self, name: &str, data: Option<&str>);
}
