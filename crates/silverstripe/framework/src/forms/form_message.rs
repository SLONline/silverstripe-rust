//! `SilverStripe\Forms\FormMessage` (trait used by Form and FormField).

use crate::forms::validation::{CAST_HTML, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;

#[derive(Clone, Debug, Default)]
/// The message state of `SilverStripe\Forms\FormMessage` (a PHP trait of Form and FormField).
pub struct FormMessage {
    /// `$message`: the message text (or HTML).
    pub message: String,
    /// `$messageType`: e.g. `error`, `good`, `warning`.
    pub message_type: String,
    /// `$messageCast`: `text` or `html` (None = not set).
    pub message_cast: Option<String>,
}

impl FormMessage {
    /// FormMessage::getMessage(): an HTML message passes through XssSanitiser
    pub fn get_message(&self) -> String {
        if self.is_html() {
            return crate::core::xss_sanitiser::XssSanitiser::default().sanitise_string(&self.message);
        }
        self.message.clone()
    }

    /// `FormMessage::getMessageType()`.
    pub fn get_message_type(&self) -> &str {
        &self.message_type
    }

    /// `FormMessage::getMessageCast()`.
    pub fn get_message_cast(&self) -> Option<&str> {
        self.message_cast.as_deref()
    }

    /// FormMessage::setMessage()
    pub fn set_message(&mut self, message: &str, message_type: &str, message_cast: &str) {
        self.message = message.into();
        self.message_type = message_type.into();
        self.message_cast = Some(message_cast.into());
    }

    /// Form::clearMessage() → setMessage(null)
    pub fn clear(&mut self) {
        self.set_message("", TYPE_ERROR, CAST_TEXT);
    }

    /// FormMessage::appendMessage() (a mismatch without `force` is a PHP exception; it is ignored here)
    pub fn append_message(&mut self, message: &str, message_type: &str, message_cast: &str, force: bool) {
        if message.is_empty() {
            return;
        }
        if self.message.is_empty() || self.message == "0" {
            return self.set_message(message, message_type, message_cast);
        }
        let can_be_merged = message_type == self.message_type && Some(message_cast) == self.get_message_cast();
        if !can_be_merged && !force {
            return;
        }
        if can_be_merged && self.message.contains(message) {
            return;
        }
        let message = if can_be_merged {
            let separator = if message_cast == CAST_HTML { "<br />" } else { "\n" };
            format!("{}{separator}{message}", self.message)
        } else {
            message.to_string()
        };
        self.set_message(&message, message_type, message_cast);
    }

    /// FormMessage::getMessageCastingHelper(): `Text`, `HTMLFragment` or none
    pub fn is_html(&self) -> bool {
        self.get_message_cast() == Some(CAST_HTML)
    }

    /// FormMessage::getSchemaMessage()
    pub fn get_schema_message(&self) -> PhpValue {
        let message = self.get_message();
        let message = message.as_str();
        if message.is_empty() || message == "0" {
            return PhpValue::Null;
        }
        let value = if self.is_html() { PhpValue::assoc(vec![("html", PhpValue::str(message))]) } else { PhpValue::str(message) };
        PhpValue::assoc(vec![("value", value), ("type", PhpValue::str(self.get_message_type()))])
    }
}
