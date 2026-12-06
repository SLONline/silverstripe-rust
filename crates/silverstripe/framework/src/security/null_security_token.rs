//! `SilverStripe\Security\NullSecurityToken` – the token of SecurityToken::disable(): every value
//! passes the check, no value is generated and nothing is added to a form or a URL.

use crate::control::request::HttpRequest;
use crate::forms::field_list::FieldList;

/// `NullSecurityToken`: the disabled security token.
pub struct NullSecurityToken;

impl NullSecurityToken {
    /// check($compare)
    pub fn check(_compare: Option<&str>) -> bool {
        true
    }

    /// checkRequest($request)
    pub fn check_request(_request: &HttpRequest) -> bool {
        true
    }

    /// updateFieldSet($fieldset): removes the token field in case it was added beforehand
    pub fn update_field_set(fieldset: &FieldList) -> bool {
        fieldset.remove_by_name(super::security_token::SecurityToken::DEFAULT_NAME, false);
        false
    }

    /// addToUrl($url)
    pub fn add_to_url(url: &str) -> String {
        url.to_string()
    }

    /// getValue()
    pub fn get_value() -> Option<String> {
        None
    }

    /// generate()
    pub fn generate() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_passes() {
        assert!(NullSecurityToken::check(None));
        assert!(NullSecurityToken::check(Some("x")));
        assert_eq!(NullSecurityToken::add_to_url("/a?b=1"), "/a?b=1");
        assert_eq!(NullSecurityToken::get_value(), None);
    }
}
