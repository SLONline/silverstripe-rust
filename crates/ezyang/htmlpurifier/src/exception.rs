//! `HTMLPurifier_Exception`: exceptions thrown by HTML Purifier (see [`crate::php::throw`]).

/// the PHP class name
pub const CLASS: &str = "HTMLPurifier_Exception";

/// `throw new HTMLPurifier_Exception($msg)`
pub fn throw(msg: impl Into<String>) -> ! {
    crate::php::throw(CLASS, msg)
}
