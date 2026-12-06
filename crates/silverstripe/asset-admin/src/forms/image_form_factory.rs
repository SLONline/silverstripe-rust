//! `SilverStripe\AssetAdmin\Forms\ImageFormFactory` – the FileFormFactory of images: the specs show the
//! dimensions. The placement tab and the updateForm() dimensions belong to the insert-media type, which is not
//! ported.

use std::rc::Rc;

use framework::forms::dropdown_field::DropdownField;
use framework::forms::field_group::FieldGroup;
use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, MERGE_DEFAULT};
use framework::forms::form_field::{rc, FieldRc, FormFieldTrait};
use framework::forms::tip::Tip;
use framework::forms::numeric_field::NumericField;
use framework::forms::optionset_field::OptionsetField;
use framework::forms::tab::Tab;
use framework::forms::text_field::TextField;
use framework::php_serialize::PhpValue;

use super::asset_form_factory::{AssetFormFactory, AssetRecord, Context};
use super::file_form_factory::{self, FileFormFactory};

/// The PHP class name of ImageFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\ImageFormFactory";
const ASSET_ADMIN: &str = "SilverStripe\\AssetAdmin\\Controller\\AssetAdmin";
/// Image::getLazyLoadingEnabled() (Image.lazy_loading_enabled)
const LAZY_LOADING_ENABLED: bool = true;

/// `ImageFormFactory`: FileFormFactory with the image specs.
pub struct ImageFormFactory {
    /// The FileFormFactory this factory extends.
    pub file_form_factory: FileFormFactory,
}

impl Default for ImageFormFactory {
    fn default() -> Self {
        ImageFormFactory { file_form_factory: FileFormFactory { specs_markup: get_specs_markup, attributes_tab: get_form_field_attributes_tab } }
    }
}

/// ImageFormFactory::getSpecsMarkup(): `WxHpx`, the size and the status flags
pub fn get_specs_markup(cx: &Context, record: &AssetRecord) -> Option<String> {
    if !record.file.exists_record(&cx.store().base_path) {
        return None;
    }
    let (w, h) = super::image_data(cx, record).map(|d| d.dimensions()).unwrap_or((0, 0));
    let dimensions = if w != 0 && h != 0 { format!("{w}x{h}px") } else { String::new() };
    let size = record.file.size(&cx.store().base_path).unwrap_or_default();
    Some(format!("<div class=\"editor__specs\">{} {} {}</div>", dimensions, size, file_form_factory::get_status_flag_markup(cx, record)))
}

/// ImageFormFactory::getFormFieldAttributesTab(): alignment, dimensions, loading, alt text and title tooltip
pub fn get_form_field_attributes_tab(cx: &Context) -> Tab {
    let tab = file_form_factory::get_form_field_attributes_tab(cx);
    let t = |k: &str, d: &str| PhpValue::Str(cx.t(&format!("{ASSET_ADMIN}.{k}"), d));
    let children = &tab.composite_field.children;
    let alignments = PhpValue::assoc(vec![
        ("leftAlone", t("AlignmentLeftAlone", "Left")),
        ("center", t("AlignmentCenter", "Center")),
        ("rightAlone", t("AlignmentRightAlone", "Right")),
        ("left", t("AlignmentLeft", "Left wrap")),
        ("right", t("AlignmentRight", "Right wrap")),
    ]);
    let mut alignment = OptionsetField::new("Alignment", Some(t("Alignment", "Alignment")), alignments, PhpValue::Null);
    alignment.base_mut().add_extra_class("insert-embed-modal__placement");
    children.insert_before("Caption", rc(alignment), false);
    let numeric = |name: &str, title: PhpValue| {
        let mut f = NumericField::new(name, Some(title), PhpValue::Null, Some(5));
        f.base_mut().add_extra_class("flexbox-area-grow");
        rc(f)
    };
    let mut dimensions = FieldGroup::new(None, vec![numeric("Width", t("ImageWidth", "Width")), numeric("Height", t("ImageHeight", "Height"))]);
    dimensions.composite_field.form_field.add_extra_class("fieldgroup--fill-width");
    dimensions.composite_field.form_field.name = "Dimensions".into();
    children.insert_after("Alignment", rc(dimensions), false);
    if LAZY_LOADING_ENABLED {
        let tip = cx.t(
            &format!("{ASSET_ADMIN}.LoadingTitleTip"),
            "Lazy loading can increase perceived page performance by slightly delaying media loading. Eager loading will load files as soon as possible and can be used if the image is in view as the page loads (above or near the fold).",
        );
        let source = PhpValue::assoc(vec![("", t("LazyDefault", "Lazy (default)")), ("eager", t("Eager", "Eager"))]);
        let mut loading = DropdownField::new("Loading", Some(t("Loading", "Loading")), source, PhpValue::Null);
        loading.base_mut().title_tip = Tip::new(&tip, Some("normal"), None).ok();
        children.insert_after("Dimensions", rc(loading), false);
    }
    let mut alt = TextField::new("AltText", Some(t("AltText", "Alternative text (alt)")), PhpValue::str(""), None);
    alt.tip = Tip::new(
        &cx.t(
            &format!("{ASSET_ADMIN}.AltTextTip"),
            "Description for visitors who are unable to view the image (using screenreaders or image blockers). Recommended for images which provide unique context to the content.",
        ),
        Some("high"),
        None,
    )
    .ok();
    children.insert_after("Caption", rc(alt), false);
    let mut title = TextField::new("TitleTooltip", Some(t("TitleTooltip", "Title text (tooltip)")), PhpValue::str(""), None);
    title.tip = Tip::new(&cx.t(&format!("{ASSET_ADMIN}.TitleTooltipTip"), "Provides a long form explanation if required. Shown on hover."), Some("normal"), None).ok();
    children.insert_after("AltText", rc(title), false);
    tab
}

impl AssetFormFactory for ImageFormFactory {
    fn get_validator_fields(&self, cx: &Context) -> Vec<&'static str> {
        self.file_form_factory.get_validator_fields(cx)
    }

    /// ImageFormFactory::getForm(): the `updateForm` callback – the dimensions keep the image's proportions
    fn update_form(&self, cx: &Context, form: &Rc<Form>) {
        let Some(record) = cx.record else { return };
        let Some(dimensions) = form.fields().field_by_name("Editor.Placement.Dimensions") else { return };
        let (w, h) = super::image_data(cx, record).map(|d| d.dimensions()).unwrap_or((0, 0));
        if w != 0 && h != 0 {
            let mut d = dimensions.borrow_mut();
            d.base_mut().schema_component = Some("ProportionConstraintField".into());
            d.as_dyn_mut().set_schema_state(&PhpValue::assoc(vec![(
                "data",
                PhpValue::assoc(vec![("ratio", PhpValue::Float(w as f64 / h as f64)), ("originalWidth", PhpValue::Int(w)), ("originalHeight", PhpValue::Int(h))]),
            )]));
        }
    }

    /// ImageFormFactory::getForm(): the front end decides the default insert size
    fn after_get_form(&self, _cx: &Context, form: &Rc<Form>) {
        form.load_data_from(&PhpValue::assoc(vec![("Width", PhpValue::str("")), ("Height", PhpValue::str(""))]), MERGE_DEFAULT, &[]);
    }

    fn get_form_field_tabs(&self, cx: &Context) -> FieldRc {
        self.file_form_factory.get_form_field_tabs(cx)
    }
    fn get_form_field_details_tab(&self, cx: &Context) -> Tab {
        self.file_form_factory.get_form_field_details_tab(cx)
    }
    fn update_form_fields(&self, cx: &Context, fields: &FieldList) {
        self.file_form_factory.update_form_fields(cx, fields)
    }
    fn get_form_actions(&self, cx: &Context) -> FieldList {
        // the popover is built by the FileFormFactory part
        self.file_form_factory.get_form_actions(cx)
    }
    fn get_popover_actions(&self, cx: &Context) -> Vec<FieldRc> {
        self.file_form_factory.get_popover_actions(cx)
    }
}
