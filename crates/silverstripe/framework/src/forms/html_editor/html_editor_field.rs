//! `SilverStripe\Forms\HTMLEditor\HTMLEditorField` – a TextareaField edited with an HTML editor.
//!
//! Not ported: the `processHTML` extension hook of saveInto().

use std::rc::Rc;

use super::html_editor_config::{self, HTMLEditorConfig};
use super::html_editor_sanitiser::HTMLEditorSanitiser;
use crate::view::parsers::html_value::HtmlValue;
use crate::forms::form_field::{self, FormFieldTrait, Props};
use crate::forms::textarea_field::{self, TextareaField, TEXTAREA_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::entities401::ENTITIES;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name (`SilverStripe\Forms\HTMLEditor\HTMLEditorField`).
pub const HTML_EDITOR_FIELD: &str = "SilverStripe\\Forms\\HTMLEditor\\HTMLEditorField";
const ANCESTRY: &[&str] = &[HTML_EDITOR_FIELD, TEXTAREA_FIELD, form_field::FORM_FIELD];

/// `private static $default_rows = 20`
pub const DEFAULT_ROWS: i64 = 20;

#[derive(Clone)]
/// `HTMLEditorField`: a TextareaField edited with an HTML editor.
pub struct HTMLEditorField {
    /// The parent TextareaField.
    pub textarea_field: TextareaField,
    /// `$editorConfig`: the field's own config; None uses the active config.
    pub editor_config: Option<Rc<dyn HTMLEditorConfig>>,
}

impl HTMLEditorField {
    /// HTMLEditorField::__construct($name, $title = null, $value = '', $config = null)
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue, config: Option<Rc<dyn HTMLEditorConfig>>) -> HTMLEditorField {
        let mut textarea_field = TextareaField::parent(name, title);
        textarea_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_HTML.into());
        let mut f = HTMLEditorField { textarea_field, editor_config: None };
        if !value.is_null() {
            f.set_value(value);
        }
        if config.is_some() {
            f.editor_config = config;
        }
        f.textarea_field.rows = DEFAULT_ROWS;
        f
    }

    /// HTMLEditorField::getEditorConfig(): the instance, else the active config
    pub fn get_editor_config(&self) -> Rc<dyn HTMLEditorConfig> {
        self.editor_config.clone().unwrap_or_else(|| html_editor_config::get(None))
    }

    /// HTMLEditorField::setEditorHeight(): a clone of the config with the rows of this field (the config is shared)
    fn set_editor_height(&self, config: &Rc<dyn HTMLEditorConfig>) -> Rc<dyn HTMLEditorConfig> {
        let clone = config.clone_config();
        clone.set_rows(self.textarea_field.rows);
        clone
    }

    /// `setEditorConfig()`.
    pub fn set_editor_config(&mut self, config: Rc<dyn HTMLEditorConfig>) {
        self.editor_config = Some(config);
    }

    /// HTMLEditorField::saveInto($record): the value stored into `$record->{$name}`, the HTML sanitised by the
    /// editor config (`sanitise_server_side`). `record_field` is the DBField class the record casts the field to,
    /// None when the record has no such field (usesXmlFriendlyField()).
    pub fn save_into(&self, record_field: Option<&str>) -> Result<String, String> {
        if !uses_xml_friendly_field(record_field) {
            return Err("HTMLEditorField->saveInto(): This field should save into a HTMLText or HTMLVarchar field.".into());
        }
        let mut html_value = HtmlValue::new(&self.get_value().to_php_string());
        if SANITISE_SERVER_SIDE {
            HTMLEditorSanitiser::new(self.get_editor_config().as_ref()).sanitise(&mut html_value);
        }
        Ok(html_value.get_content())
    }
}

/// `private static $sanitise_server_side = true`
pub const SANITISE_SERVER_SIDE: bool = true;

/// HTMLEditorField::usesXmlFriendlyField(): a field the record does not have, or one cast to a DBField whose
/// escape_type is 'xml' (DBHTMLText, DBHTMLVarchar)
fn uses_xml_friendly_field(record_field: Option<&str>) -> bool {
    match record_field {
        None => true,
        Some(class) => {
            let class = class.split('(').next().unwrap_or("").trim();
            let short = class.rsplit('\\').next().unwrap_or(class);
            matches!(short, "HTMLText" | "HTMLVarchar" | "DBHTMLText" | "DBHTMLVarchar")
        }
    }
}

impl FormFieldTrait for HTMLEditorField {
    crate::form_field_boilerplate!(textarea_field.form_field);
    crate::form_field_clone!();
    /// HTMLEditorField::setValue(): ImageShortcodeProvider::regenerate_html_links() (the `regenerator` parser)
    /// first, so that the editor can see the links (ShortcodeParser::parse() returns `$content ?? ''`)
    fn set_value(&mut self, value: PhpValue) {
        let value = match value {
            PhpValue::Str(s) => PhpValue::Str(crate::view::parsers::shortcode_parser::parse_named("regenerator", &s)),
            PhpValue::Null => PhpValue::Str(String::new()),
            v => v,
        };
        self.base_mut().value = value;
    }
    /// HTMLEditorField::saveInto(): the sanitised HTML into `$record->{$name}`
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        let name = self.get_name();
        let spec = crate::orm::data_object_schema::DataObjectSchema::field_spec(record.class(), &name);
        let html = self.save_into(spec.as_deref()).map_err(crate::orm::data_object::OrmError::logic)?;
        record.set(ds, &name, PhpValue::Str(html));
        Ok(())
    }
    /// HTMLEditorField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> crate::forms::form_field::FieldRc {
        let name = self.base().name.clone();
        crate::forms::form_field::casted_copy(self, crate::forms::form_field::rc(super::html_editor_field_readonly::HTMLEditorFieldReadonly::new(&name)))
    }
    /// HTMLEditorField::performDisabledTransformation()
    fn perform_disabled_transformation(&self) -> crate::forms::form_field::FieldRc {
        self.perform_readonly_transformation()
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn type_(&self) -> Option<String> {
        Some(textarea_field::type_(self))
    }
    /// HTMLEditorField::getSchemaComponent()
    fn get_schema_component(&self) -> Option<String> {
        Some(self.get_editor_config().get_schema_component().to_string())
    }
    /// HTMLEditorField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let config = self.set_editor_height(&self.get_editor_config());
        textarea_field::get_attributes(self, &self.textarea_field).merge(&config.get_attributes())
    }
    /// HTMLEditorField::Field()
    fn field(&self, r: &Renderer, props: Props) -> String {
        self.get_editor_config().init(r);
        form_field::field(self, r, props)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        textarea_field::get_schema_data_defaults(self, &self.textarea_field)
    }
    /// HTMLEditorField::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut d = form_field::get_schema_state_defaults(self);
        let config = self.set_editor_height(&self.get_editor_config());
        d.set("data", config.get_config_schema_data());
        d
    }
    fn get_schema_validation(&self) -> PhpValue {
        textarea_field::get_schema_validation(self, &self.textarea_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        textarea_field::validator_arg(&self.textarea_field, method)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "formattedvalueentities" | "getformattedvalueentities" => {
                Some(Value::html(get_formatted_value_entities(&self.get_formatted_value().to_php_string())))
            }
            // casting FormattedValue => HTMLText
            "formattedvalue" | "getformattedvalue" => Some(Value::html(self.get_formatted_value().to_php_string())),
            _ => textarea_field::lookup(self, name, args, r),
        }
    }
}

/// HTMLEditorField::getFormattedValueEntities(): every named entity of get_html_translation_table(HTML_ENTITIES)
/// (and `&#039;`) in the value is encoded once more, except `&amp;`
pub fn get_formatted_value_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let entity_len = after.find(';').filter(|&e| {
            let name = &after[..e];
            name == "#039" || (name != "amp" && ENTITIES.iter().any(|(n, _)| *n == name && !n.starts_with('#') && *n != "apos"))
        });
        out.push_str(if entity_len.is_some() { "&amp;" } else { "&" });
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn entities() {
        assert_eq!(
            super::get_formatted_value_entities("<p>Hello &amp; &eacute; é &lt;x&gt; &#039; &quot; &foo; &</p>"),
            "<p>Hello &amp; &amp;eacute; é &amp;lt;x&amp;gt; &amp;#039; &amp;quot; &foo; &</p>"
        );
    }
}
