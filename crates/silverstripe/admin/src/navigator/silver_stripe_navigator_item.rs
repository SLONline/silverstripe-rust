//! `SilverStripe\Admin\Navigator\SilverStripeNavigatorItem` – one state of the navigator, and the record
//! API (CMSPreviewable with the Versioned state) the items read.

use std::rc::Rc;

use framework::orm::Stage;
use framework::view::Engine;

/// The CMSPreviewable record of a navigator, with what the items ask of its Versioned extension
pub trait NavigatorRecord {
    /// `get_class($record)`
    fn class_name(&self) -> String;
    /// `$record->hasExtension(Versioned::class)`
    fn has_versioned(&self) -> bool;
    /// `$record->hasStages()`
    fn has_stages(&self) -> bool;
    /// `$record->PreviewLink()`
    fn preview_link(&self) -> Option<String>;
    /// `Versioned::get_by_stage($baseClass, $stage)->byID($record->ID)?->PreviewLink()`: `None` when the
    /// record does not exist in the stage
    fn stage_preview_link(&self, stage: Stage) -> Option<Option<String>>;
    /// `$record->AbsoluteLink()`
    fn absolute_link(&self) -> Option<String>;
    /// Versioned::isArchived()
    fn is_archived(&self) -> bool;
    /// `$record instanceof RedirectorPage`
    fn is_redirector_page(&self) -> bool;
    /// the class config `show_stage_link` / `show_live_link` / `show_unversioned_preview_link`
    fn config_flag(&self, name: &str) -> bool;
    /// `Versioned::get_latest_version()?->LastEdited ?: $record->LastEdited`
    fn archive_date(&self) -> String;
    /// `$record->getCMSEditLink()`
    fn cms_edit_link(&self) -> Option<String> {
        None
    }
}

/// The reading state the items compare against
pub struct NavigatorContext {
    /// `Versioned::get_stage()`
    pub stage: Option<Stage>,
    /// `Versioned::current_archived_date()`
    pub archived_date: Option<String>,
    /// `Controller::curr() instanceof AdminController`
    pub in_admin: bool,
}

/// One SilverStripeNavigatorItem subclass
pub trait SilverStripeNavigatorItem {
    /// `static::class`
    fn class(&self) -> &'static str;
    /// the `priority` config
    fn get_priority(&self) -> i64;
    /// getTitle()
    fn get_title(&self, e: &Engine) -> String;
    /// getLink()
    fn get_link(&self) -> Option<String> {
        None
    }
    /// isActive()
    fn is_active(&self) -> bool {
        false
    }
    /// canView()
    fn can_view(&self) -> bool {
        true
    }
    /// getName(): the class name after the first `_`
    fn get_name(&self) -> String {
        let class = self.class();
        match class.find('_') {
            Some(i) => class[i + 1..].to_string(),
            None => class.to_string(),
        }
    }
}

/// SilverStripeNavigatorItem::isArchived()
pub fn is_archived(record: &dyn NavigatorRecord) -> bool {
    if !record.has_versioned() || !record.has_stages() {
        return false;
    }
    record.is_archived()
}

/// a SilverStripeNavigatorItem subclass: its constructor (`new $class($record)`)
pub type ItemFactory = fn(Rc<dyn NavigatorRecord>, Rc<NavigatorContext>) -> Box<dyn SilverStripeNavigatorItem>;

/// ClassInfo::subclassesFor(SilverStripeNavigatorItem::class) (registered by the modules)
static ITEMS: std::sync::RwLock<Vec<(&'static str, ItemFactory)>> = std::sync::RwLock::new(Vec::new());

/// Add a navigator item class (once, at startup)
pub fn register_item(class: &'static str, f: ItemFactory) {
    let mut items = ITEMS.write().unwrap();
    if !items.iter().any(|(c, _)| *c == class) {
        items.push((class, f));
        // ClassInfo::subclassesFor() lists the classes by lower-cased name
        items.sort_by_key(|(c, _)| c.to_ascii_lowercase());
    }
}

/// the registered item classes
pub fn item_classes() -> Vec<(&'static str, ItemFactory)> {
    ITEMS.read().unwrap().clone()
}
