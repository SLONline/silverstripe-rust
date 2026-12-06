//! `HTMLPurifier_VarParserException`: a value could not be parsed into the directive's type.

/// the PHP class name
pub const CLASS: &str = "HTMLPurifier_VarParserException";

/// `throw new HTMLPurifier_VarParserException($msg)`
pub fn throw(msg: impl Into<String>) -> ! {
    crate::php::throw(CLASS, msg)
}
