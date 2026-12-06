//! `SilverStripe\CMS\Controllers\LeftAndMainRecordIconsExtension` (cms/code/Controllers/LeftAndMainRecordIconsExtension.php)

use admin::admin_controller::AdminRequest;
use framework::core::convert::raw2htmlid;
use framework::view::requirements::Requirements;
use framework::view::Engine;

use crate::controllers::cms_main::CMS_RECORD_ICONS_ID;

/// The DataObject classes with an uninherited `cms_icon` (and no `cms_icon_class`), in manifest order:
/// none of the installed classes has one (SiteTree and its subclasses use `cms_icon_class`)
pub const CMS_ICONS: &[(&str, &str)] = &[];

/// LeftAndMainRecordIconsExtension::onInit()
pub fn on_init(_req: &AdminRequest, engine: &Engine, r: &mut Requirements) {
    r.custom_css(generate_record_icons_css(engine), Some(CMS_RECORD_ICONS_ID));
}

/// LeftAndMainRecordIconsExtension::generateRecordIconsCss(): a CSS rule per record class with an icon URL
pub fn generate_record_icons_css(engine: &Engine) -> String {
    let mut css = String::new();
    for (class, icon) in CMS_ICONS {
        // Generate a record type for this class if there's a relevant icon URL
        if let Some(icon_url) = get_record_icon_url(engine, icon) {
            let css_class = raw2htmlid(class);
            let selector = format!(".record-icon.class-{css_class}, li.class-{css_class} > a .jstree-recordicon");
            css.push_str(&format!("{selector} {{ background: transparent url('{icon_url}') 0 0 no-repeat; }}"));
        }
    }
    css
}

/// CMSMain::getRecordIconUrl(): a data URI as it is, else the URL of the (themed) resource
fn get_record_icon_url(engine: &Engine, icon: &str) -> Option<String> {
    if icon.is_empty() {
        return None;
    }
    if icon.contains("data:image/") {
        return Some(icon.to_string());
    }
    if let Some(url) = engine.themed_resource_url(icon) {
        return Some(url);
    }
    std::path::Path::new(icon).exists().then(|| engine.resource_url(icon))
}
