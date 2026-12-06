//! `SilverStripe\Forms\GridField\FormAction\AttributeStore`: a GridField_FormAction StateStore that keeps the
//! action's state in a `data-action-state` attribute of the button, posted back as the `ActionState` request var.
//!
//! The SS6 config (_config/gridfield.yml) injects SessionStore as the StateStore, which grid_field_form_action.rs
//! implements; this store is the alternative a site can configure.

use crate::php_serialize::PhpValue;

/// PHP class name (`SilverStripe\Forms\GridField\FormAction\AttributeStore`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\FormAction\\AttributeStore";

/// `AttributeStore`: keeps a GridField_FormAction's state in a `data-action-state` attribute.
pub struct AttributeStore;

impl AttributeStore {
    /// save(): the attributes to add to the form action (`data-action-state` => json_encode($state))
    pub fn save(&self, _id: &str, state: &PhpValue) -> Vec<(String, String)> {
        vec![("data-action-state".into(), state.json_encode())]
    }

    /// load(): `(array) json_decode((string) $request->requestVar('ActionState'), true)`
    pub fn load(&self, action_state: Option<&str>) -> PhpValue {
        match PhpValue::json_decode(action_state.unwrap_or("")) {
            Some(PhpValue::Array(a)) => PhpValue::Array(a),
            // (array) of a scalar: [scalar]; of null: []
            Some(PhpValue::Null) | None => PhpValue::Array(vec![]),
            Some(v) => PhpValue::list(vec![v]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::php_serialize::Key;

    #[test]
    fn save_and_load() {
        let state = PhpValue::Array(vec![(Key::Str("grid".into()), PhpValue::str("Pages")), (Key::Str("actionName".into()), PhpValue::str("delete"))]);
        let attrs = AttributeStore.save("gf_1", &state);
        assert_eq!(attrs, vec![("data-action-state".to_string(), r#"{"grid":"Pages","actionName":"delete"}"#.to_string())]);
        assert_eq!(AttributeStore.load(Some(&attrs[0].1)).json_encode(), r#"{"grid":"Pages","actionName":"delete"}"#);
        assert_eq!(AttributeStore.load(None).json_encode(), "[]");
        assert_eq!(AttributeStore.load(Some("5")).json_encode(), "[5]");
    }
}
