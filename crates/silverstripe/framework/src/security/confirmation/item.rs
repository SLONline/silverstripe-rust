//! SilverStripe\Security\Confirmation\Item – one thing to confirm (stored serialized in the session)

use crate::php_serialize::{unserialize, PhpValue};

/// PHP class name `SilverStripe\Security\Confirmation\Item`.
pub const ITEM_CLASS: &str = "SilverStripe\\Security\\Confirmation\\Item";

#[derive(Clone, Debug, PartialEq)]
/// `Confirmation\Item`: one item to confirm (token, name, description, confirmed flag).
pub struct Item {
    token: String,
    name: String,
    description: String,
    confirmed: bool,
}

impl Item {
    /// Item::__construct($token, $name, $description)
    pub fn new(token: &str, name: &str, description: &str) -> Item {
        Item { token: token.into(), name: name.into(), description: description.into(), confirmed: false }
    }

    /// `Item::getToken()`
    pub fn get_token(&self) -> &str {
        &self.token
    }

    /// `Item::getName()`
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// `Item::getDescription()`
    pub fn get_description(&self) -> &str {
        &self.description
    }

    /// `Item::isConfirmed()`
    pub fn is_confirmed(&self) -> bool {
        self.confirmed
    }

    /// `Item::confirm()`: marks the item as confirmed.
    pub fn confirm(&mut self) {
        self.confirmed = true;
    }

    /// the private property name of serialize(): "\0Class\0prop"
    fn prop(name: &str) -> String {
        format!("\0{ITEM_CLASS}\0{name}")
    }

    /// serialize($item)
    pub fn to_php(&self) -> PhpValue {
        let props = PhpValue::Array(vec![
            (crate::php_serialize::Key::Str(Self::prop("token")), PhpValue::str(self.token.as_str())),
            (crate::php_serialize::Key::Str(Self::prop("name")), PhpValue::str(self.name.as_str())),
            (crate::php_serialize::Key::Str(Self::prop("description")), PhpValue::str(self.description.as_str())),
            (crate::php_serialize::Key::Str(Self::prop("confirmed")), PhpValue::Bool(self.confirmed)),
        ]);
        // `a:4:{…}` without the `a:` is the object's property body
        let body = props.to_serialized()[2..].to_string();
        PhpValue::Object(ITEM_CLASS.into(), body)
    }

    /// unserialize() of a stored item
    pub fn from_php(v: &PhpValue) -> Option<Item> {
        let PhpValue::Object(class, body) = v else { return None };
        if class != ITEM_CLASS {
            return None;
        }
        let props = unserialize(&format!("a:{body}"))?;
        let s = |p: &str| props.get(&Self::prop(p)).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        Some(Item {
            token: s("token"),
            name: s("name"),
            description: s("description"),
            confirmed: matches!(props.get(&Self::prop("confirmed")), Some(PhpValue::Bool(true))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_roundtrip() {
        let s = "O:39:\"SilverStripe\\Security\\Confirmation\\Item\":4:{s:46:\"\0SilverStripe\\Security\\Confirmation\\Item\0token\";s:78:\"SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\UrlPathStartswith::dev/\";s:45:\"\0SilverStripe\\Security\\Confirmation\\Item\0name\";s:22:\"URL begins with \"dev/\"\";s:52:\"\0SilverStripe\\Security\\Confirmation\\Item\0description\";s:32:\"The complete URL is: \"dev/tasks\"\";s:50:\"\0SilverStripe\\Security\\Confirmation\\Item\0confirmed\";b:0;}";
        let item = Item::from_php(&unserialize(s).unwrap()).unwrap();
        assert_eq!(item.get_name(), "URL begins with \"dev/\"");
        assert_eq!(item.to_php().to_serialized(), s);
    }
}
