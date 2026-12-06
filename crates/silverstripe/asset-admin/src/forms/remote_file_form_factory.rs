//! `SilverStripe\AssetAdmin\Forms\RemoteFileFormFactory` – the "Insert media from URL" forms of the
//! WYSIWYG: `create` (the URL to embed) and `edit` (the preview, caption, placement and size of the embed).
//!
//! The URL is checked against the scheme, host and port lists before the embed is read. Reading the embed
//! (`Embeddable`, the oEmbed / page metadata of the URL) is framework's EmbedContainer, or the resolver of
//! `set_embed_resolver()`.

use std::rc::Rc;
use std::sync::RwLock;

use framework::forms::composite_field::CompositeField;
use framework::forms::field_group::FieldGroup;
use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken};
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FieldRc, FormFieldTrait};
use framework::forms::hidden_field::HiddenField;
use framework::forms::literal_field::LiteralField;
use framework::forms::optionset_field::OptionsetField;
use framework::forms::text_field::TextField;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use crate::exceptions::InvalidRemoteUrlException;

/// The PHP class name of RemoteFileFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\RemoteFileFormFactory";
const ASSET_ADMIN: &str = "SilverStripe\\AssetAdmin\\Controller\\AssetAdmin";

/// `private static $fileurl_scheme_whitelist` …
pub const FILEURL_SCHEME_WHITELIST: &[&str] = &["http", "https"];
/// `private static $fileurl_scheme_blacklist`.
pub const FILEURL_SCHEME_BLACKLIST: &[&str] = &[];
/// `private static $fileurl_domain_whitelist`.
pub const FILEURL_DOMAIN_WHITELIST: &[&str] = &[];
/// `private static $fileurl_domain_blacklist`.
pub const FILEURL_DOMAIN_BLACKLIST: &[&str] = &[];
/// `private static $fileurl_port_whitelist`.
pub const FILEURL_PORT_WHITELIST: &[i64] = &[80, 443];
/// `private static $fileurl_port_blacklist`.
pub const FILEURL_PORT_BLACKLIST: &[i64] = &[];
/// `private static $enabled`
pub const ENABLED: bool = true;

/// What the edit form reads of an `Embeddable`
pub struct Embed {
    /// `getWidth()`.
    pub width: PhpValue,
    /// `getHeight()`.
    pub height: PhpValue,
    /// `getPreviewURL()`.
    pub preview_url: String,
    /// `getName()`.
    pub name: String,
}

/// An embed of a URL: `Err` is the exception reading it threw (NetworkException / RequestException code
/// and message), `Ok(None)` an embed that does not validate()
pub type EmbedResolver = fn(&str) -> Result<Option<Embed>, (i64, String)>;

static RESOLVER: RwLock<Option<EmbedResolver>> = RwLock::new(None);

/// The edit form's reads of framework's EmbedContainer (validate(), then the size, preview and name)
fn embed_container(engine: &Engine, url: &str) -> Result<Option<Embed>, (i64, String)> {
    use framework::view::embed::embeddable::Embeddable;
    let embed = framework::view::embed::embed_container::EmbedContainer::new(url);
    let err = |e: framework::view::embed::embed_container::EmbedError| (e.code, e.message);
    if !embed.validate().map_err(err)? {
        return Ok(None);
    }
    Ok(Some(Embed {
        width: PhpValue::Int(embed.get_width().map_err(err)?),
        height: PhpValue::Int(embed.get_height().map_err(err)?),
        preview_url: embed.get_preview_url(&engine.url_generator).map_err(err)?,
        name: embed.get_name().map_err(err)?,
    }))
}

/// Injector Embeddable: the service that reads the embed of a URL
pub fn set_embed_resolver(resolver: EmbedResolver) {
    *RESOLVER.write().unwrap() = Some(resolver);
}

/// The form type and URL of the context (`['type' => 'create']`, `['type' => 'edit', 'url' => …]`)
pub struct RemoteContext<'a> {
    /// `create` or `edit`.
    pub type_: &'a str,
    /// The URL of the edit form.
    pub url: Option<&'a str>,
}

/// RemoteFileFormFactory::getForm(): Err is the exception of the edit form (code, message)
pub fn get_form(
    engine: &Engine,
    form_action: &str,
    name: &str,
    security_id: &str,
    context: &RemoteContext,
) -> Result<Option<Rc<Form>>, InvalidRemoteUrlException> {
    // Allow form to be disabled
    if !ENABLED {
        return Ok(None);
    }
    let fields = get_form_fields(engine, context)?;
    let actions = get_form_actions(engine, context);
    let token = SecurityToken { name: "SecurityID".into(), value: security_id.into() };
    let form = Form::new(&[], name, Some(fields), Some(actions), None, Some(token));
    form.set_form_action(form_action);
    form.add_extra_class("form--fill-height");
    form.add_extra_class("form--no-dividers");
    form.add_extra_class(&format!("insert-embed-modal--{}", context.type_.to_lowercase()));
    Ok(Some(form))
}

fn get_form_fields(engine: &Engine, context: &RemoteContext) -> Result<FieldList, InvalidRemoteUrlException> {
    match context.type_ {
        "create" => Ok(get_create_form_fields(engine)),
        "edit" => get_edit_form_fields(engine, context),
        // InvalidArgumentException
        t => Err(InvalidRemoteUrlException::new(0, format!("Unknown media form type: {t}"))),
    }
}

fn primary(action: FormAction) -> FieldRc {
    let action = rc(action);
    action.borrow_mut().as_dyn_mut().set_schema_data(&PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("buttonStyle", PhpValue::str("primary"))]))]));
    action
}

fn get_form_actions(engine: &Engine, context: &RemoteContext) -> FieldList {
    let t = |k: &str, d: &str| engine.translate(&format!("{CLASS}.{k}"), d);
    let actions = match context.type_ {
        "create" => vec![primary(FormAction::new("addmedia", &t("AddMedia", "Add media")))],
        "edit" => vec![primary(FormAction::new("insertmedia", &t("InsertMedia", "Insert media"))), rc(FormAction::new("cancel", &t("Cancel", "Cancel")))],
        _ => vec![],
    };
    FieldList::new(actions)
}

fn get_create_form_fields(engine: &Engine) -> FieldList {
    let mut url = TextField::new("Url", Some(PhpValue::str("Embed URL")), PhpValue::str(""), None);
    url.form_field.input_type = "url".into();
    url.form_field.add_extra_class("insert-embed-modal__url-create");
    url.form_field.description =
        Some(engine.translate(&format!("{CLASS}.UrlDescription"), "Embed Youtube and Vimeo videos, images and other media directly from the web."));
    FieldList::new(vec![rc(url)])
}

fn get_edit_form_fields(engine: &Engine, context: &RemoteContext) -> Result<FieldList, InvalidRemoteUrlException> {
    // Check if the url is valid
    let url = match context.url {
        Some(u) if !php_empty(u) => u.trim(),
        _ => return Ok(get_create_form_fields(engine)),
    };
    // Get embed
    validate_url(engine, url)?;
    let resolver = *RESOLVER.read().unwrap();
    let resolved = match resolver {
        Some(r) => r(url),
        // Injector Embeddable: framework's EmbedContainer
        None => embed_container(engine, url),
    };
    let embed = match resolved {
        Err((code, message)) => return Err(InvalidRemoteUrlException::new(code, message)),
        Ok(Some(embed)) => embed,
        // validateEmbed()
        _ => {
            return Err(InvalidRemoteUrlException::new(
                0,
                engine.translate(&format!("{CLASS}.ERROR_EMBED"), "There is currently no embeddable media available from this URL"),
            ))
        }
    };
    let a = |k: &str, d: &str| PhpValue::Str(engine.translate(&format!("{ASSET_ADMIN}.{k}"), d));
    let alignments = PhpValue::assoc(vec![
        ("leftAlone", a("AlignmentLeftAlone", "Left")),
        ("center", a("AlignmentCenter", "Center")),
        ("rightAlone", a("AlignmentRightAlone", "Right")),
        ("left", a("AlignmentLeft", "Left wrap")),
        ("right", a("AlignmentRight", "Right wrap")),
    ]);
    let (width, height) = (embed.width.clone(), embed.height.clone());
    let mut preview = LiteralField::new("Preview", &format!("<img src=\"{}\" class=\"insert-embed-modal__preview\" />", embed.preview_url));
    preview.base_mut().add_extra_class("insert-embed-modal__preview-container");
    let mut url_preview = TextField::new("UrlPreview", Some(PhpValue::Str(embed.name.clone())), PhpValue::str(url), None);
    url_preview.form_field.readonly = true;
    let mut placement = OptionsetField::new("Placement", Some(a("Placement", "Placement")), alignments, PhpValue::Null);
    placement.base_mut().add_extra_class("insert-embed-modal__placement");
    let size = |name: &str, value: &PhpValue, k: &str, d: &str| {
        let mut f = TextField::new(name, Some(PhpValue::str("")), value.clone(), Some(5));
        f.form_field.right_title = Some(engine.translate(&format!("{ASSET_ADMIN}.{k}"), d));
        f.form_field.add_extra_class("flexbox-area-grow");
        rc(f)
    };
    let mut dimensions = FieldGroup::new(
        Some(&engine.translate(&format!("{ASSET_ADMIN}.ImageSpecs"), "Dimensions")),
        vec![size("Width", &width, "ImageWidth", "Width"), size("Height", &height, "ImageHeight", "Height")],
    );
    dimensions.base_mut().add_extra_class("fieldgroup--fill-width");
    dimensions.composite_field.form_field.name = "Dimensions".into();
    let (w, h) = (width.to_float(), height.to_float());
    if w != 0.0 && h != 0.0 {
        dimensions.composite_field.form_field.schema_component = Some("ProportionConstraintField".into());
        (&mut dimensions as &mut dyn FormFieldTrait).set_schema_state(&PhpValue::assoc(vec![(
            "data",
            PhpValue::assoc(vec![("ratio", PhpValue::Float(w / h)), ("isRemoteFile", PhpValue::Bool(true))]),
        )]));
    }
    let mut inner = CompositeField::new(vec![
        rc(url_preview),
        rc(HiddenField::new("Url", Some(PhpValue::Bool(false)), PhpValue::str(url))),
        rc(TextField::new("CaptionText", Some(a("Caption", "Caption")), PhpValue::str(""), None)),
        rc(placement),
        rc(dimensions),
    ]);
    inner.form_field.add_extra_class("flexbox-area-grow");
    let mut fields = CompositeField::new(vec![
        rc(preview),
        rc(HiddenField::new("PreviewUrl", Some(PhpValue::str("PreviewUrl")), PhpValue::Str(embed.preview_url.clone()))),
        rc(inner),
    ]);
    fields.form_field.add_extra_class("insert-embed-modal__fields--fill-width");
    Ok(FieldList::new(vec![rc(fields)]))
}

/// PHP empty() of a string
fn php_empty(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// The parts of parse_url() the checks read: (scheme, host, port)
fn parse_url(url: &str) -> (Option<String>, Option<String>, Option<i64>) {
    let mut rest = url;
    let mut scheme = None;
    if let Some(i) = rest.find(':') {
        let s = &rest[..i];
        if !s.is_empty() && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
            scheme = Some(s.to_string());
            rest = &rest[i + 1..];
        }
    }
    let Some(after) = rest.strip_prefix("//") else { return (scheme, None, None) };
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let authority = &after[..end];
    // `scheme:///path`: parse_url() fails (false)
    if authority.is_empty() && scheme.is_some() {
        return (None, None, None);
    }
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || host_port.starts_with('[') => (h, p.parse::<i64>().ok()),
        _ => (host_port, None),
    };
    (scheme, Some(host.to_string()).filter(|h| !h.is_empty()), port)
}

/// Director::is_absolute_url()
fn is_absolute_url(url: &str) -> bool {
    let url = url.split('?').next().unwrap_or("");
    let url = url.split('#').next().unwrap_or("");
    let colon = url.find(':');
    let slash = url.find('/');
    parse_url(url).1.is_some()
        || url.trim_start().starts_with("//")
        || colon.is_some_and(|c| slash.is_none_or(|s| c < s))
}

/// validateUrl(): absolute, scheme, host and port
fn validate_url(engine: &Engine, url: &str) -> Result<(), InvalidRemoteUrlException> {
    let err = |k: &str, d: &str| Err(InvalidRemoteUrlException::new(0, engine.translate(&format!("{CLASS}.{k}"), d)));
    if !is_absolute_url(url) {
        return err("ERROR_ABSOLUTE", "Only absolute urls can be embedded");
    }
    let (scheme, host, port) = parse_url(url);
    let scheme = scheme.unwrap_or_default().to_lowercase();
    if scheme.is_empty()
        || (!FILEURL_SCHEME_WHITELIST.is_empty() && !FILEURL_SCHEME_WHITELIST.contains(&scheme.as_str()))
        || FILEURL_SCHEME_BLACKLIST.contains(&scheme.as_str())
    {
        return err("ERROR_SCHEME", "This file scheme is not allowed");
    }
    let host = host.unwrap_or_default().to_lowercase();
    if host.is_empty()
        || (!FILEURL_DOMAIN_WHITELIST.is_empty() && !FILEURL_DOMAIN_WHITELIST.contains(&host.as_str()))
        || FILEURL_DOMAIN_BLACKLIST.contains(&host.as_str())
    {
        return err("ERROR_HOSTNAME", "This file hostname is not allowed");
    }
    if let Some(port) = port.filter(|p| *p != 0) {
        if (!FILEURL_PORT_WHITELIST.is_empty() && !FILEURL_PORT_WHITELIST.contains(&port)) || FILEURL_PORT_BLACKLIST.contains(&port) {
            return err("ERROR_PORT", "This file port is not allowed");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_parts() {
        assert_eq!(parse_url("https://x.com:8080/a?b"), (Some("https".into()), Some("x.com".into()), Some(8080)));
        assert_eq!(parse_url("ftp://u:p@x.com/a"), (Some("ftp".into()), Some("x.com".into()), None));
        assert_eq!(parse_url("/rel"), (None, None, None));
        assert!(is_absolute_url("http://x.com"));
        assert!(is_absolute_url("//x.com"));
        assert!(is_absolute_url("mailto:a"));
        assert!(!is_absolute_url("/rel"));
        assert!(!is_absolute_url(""));
        assert_eq!(parse_url("http:///a"), (None, None, None));
    }
}
