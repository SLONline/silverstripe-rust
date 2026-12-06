//! `SilverStripe\Core\Validation\ValidationResult` – the messages and validity of a validation; serialized
//! into the session by Form::setSessionValidationResult()

use crate::php_serialize::{unserialize, Key, PhpValue};

/// The PHP class name `SilverStripe\Core\Validation\ValidationResult`.
pub const VALIDATION_RESULT_CLASS: &str = "SilverStripe\\Core\\Validation\\ValidationResult";

/// ValidationResult::TYPE_* / CAST_*
pub const TYPE_ERROR: &str = "error";
/// `ValidationResult::TYPE_GOOD`
pub const TYPE_GOOD: &str = "good";
/// `ValidationResult::TYPE_WARNING`
pub const TYPE_WARNING: &str = "warning";
/// `ValidationResult::CAST_TEXT`: the message is plain text.
pub const CAST_TEXT: &str = "text";
/// `ValidationResult::CAST_HTML`: the message is HTML.
pub const CAST_HTML: &str = "html";
/// `ValidationResult::TYPE_INFO`
pub const TYPE_INFO: &str = "info";

/// One message of a ValidationResult (its metadata array in PHP).
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationMessage {
    /// `message`: the message text.
    pub message: String,
    /// `fieldName`: the field the message is for ('' for a form-level message).
    pub field_name: String,
    /// `messageType`: one of the `TYPE_*` constants.
    pub message_type: String,
    /// `messageCast`: `CAST_TEXT` or `CAST_HTML`.
    pub cast: String,
    /// the message's `$code` key (None: a numeric key)
    pub code: Option<String>,
    /// `modelClass`: the class of the record validated.
    pub model_class: String,
    /// `recordID`: the ID of the record validated.
    pub record_id: PhpValue,
}

impl ValidationMessage {
    fn new(field: &str, message: &str, ty: &str, cast: &str) -> Self {
        ValidationMessage {
            message: message.into(),
            field_name: field.into(),
            message_type: ty.into(),
            cast: cast.into(),
            code: None,
            model_class: String::new(),
            record_id: PhpValue::Null,
        }
    }

    /// the message's metadata array
    fn metadata(&self) -> PhpValue {
        PhpValue::Array(vec![
            (Key::Str("message".into()), PhpValue::str(self.message.clone())),
            (Key::Str("fieldName".into()), PhpValue::str(self.field_name.clone())),
            (Key::Str("messageType".into()), PhpValue::str(self.message_type.clone())),
            (Key::Str("messageCast".into()), PhpValue::str(self.cast.clone())),
            (Key::Str("modelClass".into()), PhpValue::str(self.model_class.clone())),
            (Key::Str("recordID".into()), self.record_id.clone()),
        ])
    }
}

/// `SilverStripe\Core\Validation\ValidationResult`: the messages and validity of a validation.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationResult {
    /// The messages, in the order added.
    pub messages: Vec<ValidationMessage>,
    /// False once an error message was added.
    pub is_valid: bool,
    model_class: String,
    record_id: PhpValue,
}

impl Default for ValidationResult {
    fn default() -> Self {
        ValidationResult { messages: vec![], is_valid: true, model_class: String::new(), record_id: PhpValue::Null }
    }
}

impl ValidationResult {
    /// `__construct()`: a valid result with no messages.
    pub fn new() -> Self {
        Self::default()
    }

    /// getModelClass()
    pub fn get_model_class(&self) -> &str {
        &self.model_class
    }

    /// setModelClass($modelClass)
    pub fn set_model_class(&mut self, model_class: &str) -> &mut Self {
        self.model_class = model_class.into();
        self
    }

    /// getRecordID()
    pub fn get_record_id(&self) -> &PhpValue {
        &self.record_id
    }

    /// setRecordID($recordID)
    pub fn set_record_id(&mut self, record_id: PhpValue) -> &mut Self {
        self.record_id = record_id;
        self
    }

    /// addFieldMessage($fieldName, $message, $messageType, $code, $cast): a message under its `$code` key
    /// (replacing one with that code), else appended; a numeric code is an InvalidArgumentException
    pub fn add_field_message_coded(&mut self, field: &str, message: &str, ty: &str, code: &str, cast: &str) -> Result<&mut Self, String> {
        let code = (!code.is_empty() && code != "0").then(|| code.to_string());
        if let Some(c) = &code {
            if PhpValue::str(c.as_str()).is_numeric() {
                return Err(format!("Don't use a numeric code '{c}'. Use a non-numeric code instead."));
            }
        }
        let mut m = ValidationMessage::new(field, message, ty, cast);
        m.model_class = self.model_class.clone();
        m.record_id = self.record_id.clone();
        m.code = code;
        self.put(m);
        Ok(self)
    }

    /// addFieldError() with a `$code`
    pub fn add_field_error_coded(&mut self, field: &str, message: &str, ty: &str, code: &str, cast: &str) -> Result<&mut Self, String> {
        self.is_valid = false;
        self.add_field_message_coded(field, message, ty, code, cast)
    }

    /// `$this->messages[$code] = …` or `$this->messages[] = …`
    fn put(&mut self, m: ValidationMessage) {
        if let Some(code) = &m.code {
            if let Some(existing) = self.messages.iter_mut().find(|x| x.code.as_ref() == Some(code)) {
                *existing = m;
                return;
            }
        }
        self.messages.push(m);
    }

    /// ValidationResult::addMessage() – does not change validity
    pub fn add_message(&mut self, message: &str, ty: &str) {
        self.push("", message, ty);
    }

    /// ValidationResult::addError()
    pub fn add_error(&mut self, message: &str, ty: &str) {
        self.is_valid = false;
        self.push("", message, ty);
    }

    /// ValidationResult::addFieldError()
    pub fn add_field_error(&mut self, field: &str, message: &str, ty: &str) {
        self.is_valid = false;
        self.push(field, message, ty);
    }

    /// ValidationResult::addFieldMessage() with an explicit cast
    pub fn add_field_message(&mut self, field: &str, message: &str, ty: &str, cast: &str) {
        let _ = self.add_field_message_coded(field, message, ty, "", cast);
    }

    /// ValidationResult::addFieldError() with an explicit cast
    pub fn add_field_error_cast(&mut self, field: &str, message: &str, ty: &str, cast: &str) {
        self.is_valid = false;
        self.add_field_message(field, message, ty, cast);
    }

    /// ValidationResult::isValid()
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// ValidationResult::combineAnd(): array_merge() of the messages (a code replaces the same code),
    /// the other's model class and record ID where this one has none
    pub fn combine_and(&mut self, other: &ValidationResult) -> &mut Self {
        self.is_valid = self.is_valid && other.is_valid;
        for m in &other.messages {
            self.put(m.clone());
        }
        // combineModelClassAndRecordID()
        if self.model_class.is_empty() && !other.model_class.is_empty() {
            self.model_class = other.model_class.clone();
        }
        if self.record_id.is_null() && !other.record_id.is_null() {
            self.record_id = other.record_id.clone();
        }
        self
    }

    /// the PHP keys of the messages: the code, else the next integer
    fn messages_array(&self) -> PhpValue {
        let mut i = 0;
        PhpValue::Array(
            self.messages
                .iter()
                .map(|m| {
                    let key = match &m.code {
                        Some(c) => Key::Str(c.clone()),
                        None => {
                            i += 1;
                            Key::Int(i - 1)
                        }
                    };
                    (key, m.metadata())
                })
                .collect(),
        )
    }

    /// ValidationResult::getMessages() as the PHP array
    pub fn get_messages(&self) -> PhpValue {
        self.messages_array()
    }

    fn push(&mut self, field: &str, message: &str, ty: &str) {
        self.add_field_message(field, message, ty, CAST_TEXT);
    }

    /// Form::sessionMessage() / sessionError(): a fresh result with one form message
    pub fn single(message: &str, ty: &str) -> Self {
        let mut r = Self::new();
        r.add_message(message, ty);
        r
    }

    /// `serialize($result)` (__serialize(): messages and isValid)
    pub fn serialize(&self) -> String {
        let mut body = String::from("2:{s:8:\"messages\";");
        self.messages_array().serialize(&mut body);
        body.push_str(if self.is_valid { "s:7:\"isValid\";b:1;}" } else { "s:7:\"isValid\";b:0;}" });
        PhpValue::Object(VALIDATION_RESULT_CLASS.into(), body).to_serialized()
    }

    /// `unserialize()` of a stored result
    pub fn parse(s: &str) -> Option<Self> {
        let PhpValue::Object(_, body) = unserialize(s)? else { return None };
        let arr = unserialize(&format!("a:{body}"))?;
        let mut r = ValidationResult { is_valid: matches!(arr.get("isValid"), Some(PhpValue::Bool(true))), ..Default::default() };
        if let Some(PhpValue::Array(list)) = arr.get("messages") {
            for (key, m) in list {
                let g = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let mut msg = ValidationMessage::new(&g("fieldName"), &g("message"), &g("messageType"), &g("messageCast"));
                msg.model_class = g("modelClass");
                msg.record_id = m.get("recordID").cloned().unwrap_or(PhpValue::Null);
                msg.code = match key {
                    Key::Str(c) => Some(c.clone()),
                    Key::Int(_) => None,
                };
                r.messages.push(msg);
            }
        }
        Some(r)
    }

    /// messages without a field (shown on the form itself)
    pub fn form_message(&self) -> Option<(String, String)> {
        self.messages.iter().find(|m| m.field_name.is_empty()).map(|m| (m.message.clone(), m.message_type.clone()))
    }

    /// message for one field
    pub fn field_message(&self, name: &str) -> Option<(String, String)> {
        self.messages.iter().find(|m| m.field_name == name).map(|m| (m.message.clone(), m.message_type.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let php = "O:45:\"SilverStripe\\Core\\Validation\\ValidationResult\":2:{s:8:\"messages\";a:1:{i:0;a:6:{s:7:\"message\";s:19:\"\"Email\" is required\";s:9:\"fieldName\";s:5:\"Email\";s:11:\"messageType\";s:8:\"required\";s:11:\"messageCast\";s:4:\"text\";s:10:\"modelClass\";s:0:\"\";s:8:\"recordID\";N;}}s:7:\"isValid\";b:0;}";
        let r = ValidationResult::parse(php).unwrap();
        assert!(!r.is_valid);
        assert_eq!(r.field_message("Email").unwrap().1, "required");
        assert_eq!(r.serialize(), php);
    }

    #[test]
    fn codes_and_combine_like_php() {
        // PHP 8.5: codes replace in place, combineAnd() merges, a numeric code throws
        let mut a = ValidationResult::new();
        a.set_model_class("M").set_record_id(PhpValue::Int(5));
        a.add_field_message_coded("F", "one", TYPE_ERROR, "c1", CAST_TEXT).unwrap();
        a.add_message("plain", TYPE_INFO);
        a.add_field_message_coded("G", "two", TYPE_ERROR, "c1", CAST_HTML).unwrap();
        assert!(a.add_field_message_coded("", "x", TYPE_ERROR, "12", CAST_TEXT).is_err());
        let mut b = ValidationResult::new();
        b.add_error("b", TYPE_ERROR);
        a.combine_and(&b);
        assert!(!a.is_valid());
        assert_eq!(a.serialize(), PHP_COMBINED);
    }
}

#[cfg(test)]
const PHP_COMBINED: &str = "O:45:\"SilverStripe\\Core\\Validation\\ValidationResult\":2:{s:8:\"messages\";a:3:{s:2:\"c1\";a:6:{s:7:\"message\";s:3:\"two\";s:9:\"fieldName\";s:1:\"G\";s:11:\"messageType\";s:5:\"error\";s:11:\"messageCast\";s:4:\"html\";s:10:\"modelClass\";s:1:\"M\";s:8:\"recordID\";i:5;}i:0;a:6:{s:7:\"message\";s:5:\"plain\";s:9:\"fieldName\";s:0:\"\";s:11:\"messageType\";s:4:\"info\";s:11:\"messageCast\";s:4:\"text\";s:10:\"modelClass\";s:1:\"M\";s:8:\"recordID\";i:5;}i:1;a:6:{s:7:\"message\";s:1:\"b\";s:9:\"fieldName\";s:0:\"\";s:11:\"messageType\";s:5:\"error\";s:11:\"messageCast\";s:4:\"text\";s:10:\"modelClass\";s:0:\"\";s:8:\"recordID\";N;}}s:7:\"isValid\";b:0;}";
