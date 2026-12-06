//! `HTMLPurifier_HTMLModule_Forms`: XHTML 1.1 Forms module, defines all form-related elements found in
//! HTML 4.

use std::rc::Rc;

use crate::attr_transform::input::Input;
use crate::attr_transform::textarea::Textarea;
use crate::config::Config;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Forms`
pub struct Forms {
    base: HTMLModuleBase,
}

impl Forms {
    /// `new HTMLPurifier_HTMLModule_Forms()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("Forms");
        base.safe = false;
        base.content_sets.set("Block", "Form".to_string());
        base.content_sets.set("Inline", "Formctrl".to_string());
        Forms { base }
    }
}

impl Default for Forms {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Forms {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        if config.get_bool("HTML.Forms") {
            self.base.safe = true;
        }
        let form = self.base.add_element(
            "form",
            Some("Form"),
            "Required: Heading | List | Block | fieldset".into(),
            &["Common"],
            attrs(&[
                ("accept", "ContentTypes"),
                ("accept-charset", "Charsets"),
                ("action*", "URI"),
                ("method", "Enum#get,post"),
                // really ContentType, but these two are the only ones used today
                ("enctype", "Enum#application/x-www-form-urlencoded,multipart/form-data"),
            ]),
        );
        form.excludes = PArray::lookup(["form"]);
        let input = self.base.add_element(
            "input",
            Some("Formctrl"),
            "Empty".into(),
            &["Common"],
            attrs(&[
                ("accept", "ContentTypes"),
                ("accesskey", "Character"),
                ("alt", "Text"),
                ("checked", "Bool#checked"),
                ("disabled", "Bool#disabled"),
                ("maxlength", "Number"),
                ("name", "CDATA"),
                ("readonly", "Bool#readonly"),
                ("size", "Number"),
                ("src", "URI#embedded"),
                ("tabindex", "Number"),
                ("type", "Enum#text,password,checkbox,button,radio,submit,reset,file,hidden,image"),
                ("value", "CDATA"),
            ]),
        );
        input.attr_transform_post.push(Rc::new(Input::new()));
        self.base.add_element(
            "select",
            Some("Formctrl"),
            "Required: optgroup | option".into(),
            &["Common"],
            attrs(&[
                ("disabled", "Bool#disabled"),
                ("multiple", "Bool#multiple"),
                ("name", "CDATA"),
                ("size", "Number"),
                ("tabindex", "Number"),
            ]),
        );
        self.base.add_element(
            "option",
            None,
            "Optional: #PCDATA".into(),
            &["Common"],
            attrs(&[("disabled", "Bool#disabled"), ("label", "Text"), ("selected", "Bool#selected"), ("value", "CDATA")]),
        );
        // It's illegal for there to be more than one selected, but not sure how to properly implement
        // that check.
        let textarea = self.base.add_element(
            "textarea",
            Some("Formctrl"),
            "Optional: #PCDATA".into(),
            &["Common"],
            attrs(&[
                ("accesskey", "Character"),
                ("cols*", "Number"),
                ("disabled", "Bool#disabled"),
                ("name", "CDATA"),
                ("readonly", "Bool#readonly"),
                ("rows*", "Number"),
                ("tabindex", "Number"),
            ]),
        );
        textarea.attr_transform_pre.push(Rc::new(Textarea));
        let button = self.base.add_element(
            "button",
            Some("Formctrl"),
            "Optional: #PCDATA | Heading | List | Block | Inline".into(),
            &["Common"],
            attrs(&[
                ("accesskey", "Character"),
                ("disabled", "Bool#disabled"),
                ("name", "CDATA"),
                ("tabindex", "Number"),
                ("type", "Enum#button,submit,reset"),
                ("value", "CDATA"),
            ]),
        );
        // For exclusions, ideally we'd specify content sets, not literal elements, but that doesn't
        // really matter since this is a custom element and the HTMLDefinition is the definitive source.
        button.excludes = HTMLModuleBase::make_lookup(&[
            "form",
            "fieldset", // Form
            "input",
            "select",
            "textarea",
            "label",
            "button", // Formctrl
            "a",      // as per HTML 4.01 spec, this is omitted by modularization
            "isindex",
            "iframe", // legacy items
        ]);
        // Extra exclusion: img usemap="" is not permitted within this element. We'll omit this for now,
        // since we don't have any good way of indicating it yet.

        // This is HIGHLY user-unfriendly; we need a custom child-def for this to make it friendly.
        self.base.add_element("fieldset", Some("Form"), "Custom: (#WS?,legend,(Flow|#PCDATA)*)".into(), &["Common"], PArray::new());
        let label = self.base.add_element(
            "label",
            Some("Formctrl"),
            "Optional: #PCDATA | Inline".into(),
            &["Common"],
            attrs(&[
                ("accesskey", "Character"),
                // 'for' => 'IDREF', // IDREF not implemented, cannot allow
            ]),
        );
        label.excludes = PArray::lookup(["label"]);
        self.base.add_element(
            "legend",
            None,
            "Optional: #PCDATA | Inline".into(),
            &["Common"],
            attrs(&[("accesskey", "Character")]),
        );
        self.base.add_element(
            "optgroup",
            None,
            "Required: option".into(),
            &["Common"],
            attrs(&[("disabled", "Bool#disabled"), ("label*", "Text")]),
        );
        // Don't forget an injector for <isindex>. This one's a little complex because it maps to multiple
        // elements.
    }
}
