//! `SilverStripe\Admin\CMSMenu` (admin/code/CMSMenu.php) – the main CMS menu built from the registered controllers.

use std::sync::RwLock;

use framework::security::Member;
use framework::view::Engine;

use crate::admin_controller::{self, AdminClass, ADMIN_CONTROLLER};
use crate::admin_root_controller::AdminRootController;
use crate::cms_menu_item::CMSMenuItem;
use crate::left_and_main::{self, LEFT_AND_MAIN};

/// Sort key of CMSMenu::get_cms_classes()
#[derive(Clone, Copy, PartialEq)]
pub enum Sort {
    /// CMSMenu::MENU_PRIORITY
    MenuPriority,
    /// CMSMenu::URL_PRIORITY
    UrlPriority,
}

/// A pending change to the menu (`CMSMenu::$menu_item_changes`).
pub enum Change {
    /// add_menu_item() / add_menu_item_obj(): code and item.
    Add(String, CMSMenuItem),
    /// add_controller(): the item is built when the menu is (its title needs the request's locale)
    AddController(&'static AdminClass),
    /// remove_menu_item(): the item code.
    Remove(String),
}

/// CMSMenu::$menu_item_changes / $menu_is_cleared
static MENU_ITEM_CHANGES: RwLock<Vec<Change>> = RwLock::new(Vec::new());
static MENU_IS_CLEARED: RwLock<bool> = RwLock::new(false);

/// `SilverStripe\Admin\CMSMenu`: the CMS main menu.
pub struct CMSMenu;

impl CMSMenu {
    /// CMSMenu::get_cms_classes(): instantiable subclasses of `root` (LeftAndMain itself excluded),
    /// sorted by priority with PHP's usort() (stable, the float difference truncated to int)
    pub fn get_cms_classes(root: Option<&str>, sort: Sort) -> Vec<&'static AdminClass> {
        let root = root.unwrap_or(LEFT_AND_MAIN);
        let mut classes: Vec<&'static AdminClass> = admin_controller::subclasses_for(root)
            .into_iter()
            .filter(|c| c.class != LEFT_AND_MAIN && !c.is_abstract && c.class != ADMIN_CONTROLLER)
            .collect();
        let prio = |c: &AdminClass| match sort {
            Sort::MenuPriority => c.menu_priority,
            Sort::UrlPriority => c.url_priority as f64,
        };
        classes.sort_by(|a, b| ((prio(b) - prio(a)) as i64).cmp(&0));
        classes
    }

    /// CMSMenu::menuitem_for_controller()
    fn menuitem_for_controller(class: &'static AdminClass, engine: &Engine) -> Option<CMSMenuItem> {
        let url_segment = class.url_segment.filter(|s| !s.is_empty())?;
        if class.ignore_menuitem {
            return None;
        }
        let link = framework::control::join_links(&[&AdminRootController::admin_url(""), url_segment]);
        let title = left_and_main::menu_title(class, engine, true);
        Some(CMSMenuItem::new(title, link, Some(class.class), class.menu_priority, None))
    }

    /// CMSMenu::add_link(): add_menu_item() without a controller
    pub fn add_link(code: &str, title: &str, url: &str, priority: f64, attributes: Vec<(String, String)>, icon_class: Option<&str>) {
        Self::add_menu_item(code, title, url, None, priority, attributes, icon_class);
    }

    /// CMSMenu::populate_menu()
    pub fn populate_menu() {
        *MENU_IS_CLEARED.write().unwrap() = false;
    }

    /// CMSMenu::add_controller()
    pub fn add_controller(class: &'static AdminClass) {
        MENU_ITEM_CHANGES.write().unwrap().push(Change::AddController(class));
    }

    /// CMSMenu::add_menu_item(): a menu item of a controller class gets the class's menu code
    pub fn add_menu_item(
        code: &str,
        title: &str,
        url: &str,
        controller: Option<&'static str>,
        priority: f64,
        attributes: Vec<(String, String)>,
        icon_class: Option<&str>,
    ) {
        let code = match controller {
            Some(class) => Self::get_menu_code(class),
            None => code.to_string(),
        };
        Self::replace_menu_item(&code, title, url, controller, priority, attributes, icon_class);
    }

    /// CMSMenu::replace_menu_item()
    pub fn replace_menu_item(
        code: &str,
        title: &str,
        url: &str,
        controller: Option<&'static str>,
        priority: f64,
        attributes: Vec<(String, String)>,
        icon_class: Option<&str>,
    ) {
        let mut item = CMSMenuItem::new(title.into(), url.into(), controller, priority, icon_class.map(str::to_string));
        if !attributes.is_empty() {
            item.set_attributes(attributes);
        }
        Self::add_menu_item_obj(code, item);
    }

    /// CMSMenu::add_menu_item_obj()
    pub fn add_menu_item_obj(code: &str, item: CMSMenuItem) {
        MENU_ITEM_CHANGES.write().unwrap().push(Change::Add(code.into(), item));
    }

    /// CMSMenu::get_menu_item(): the item of a code (None for false)
    pub fn get_menu_item(code: &str, engine: &Engine) -> Option<CMSMenuItem> {
        Self::get_menu_items(engine).into_iter().find(|(c, _)| c == code).map(|(_, i)| i)
    }

    /// CMSMenu::remove_menu_item()
    pub fn remove_menu_item(code: &str) {
        MENU_ITEM_CHANGES.write().unwrap().push(Change::Remove(code.into()));
    }

    /// CMSMenu::remove_menu_class()
    pub fn remove_menu_class(class: &str) {
        Self::remove_menu_item(&Self::get_menu_code(class));
    }

    /// CMSMenu::clear_menu()
    pub fn clear_menu() {
        MENU_ITEM_CHANGES.write().unwrap().clear();
        *MENU_IS_CLEARED.write().unwrap() = true;
    }

    /// CMSMenu::get_menu_code(): Convert::raw2htmlname(str_replace('\\', '-', $class))
    pub fn get_menu_code(class: &str) -> String {
        let s = class.replace('\\', "-");
        let re = regex::Regex::new(r"[^a-zA-Z0-9\-_:.]+").unwrap();
        re.replace_all(&s, "").into_owned()
    }

    /// CMSMenu::get_menu_items(): by priority (descending), then title
    pub fn get_menu_items(engine: &Engine) -> Vec<(String, CMSMenuItem)> {
        let mut items: Vec<(String, CMSMenuItem)> = vec![];
        let set = |items: &mut Vec<(String, CMSMenuItem)>, code: String, item: CMSMenuItem| match items.iter_mut().find(|(c, _)| *c == code) {
            Some(e) => e.1 = item,
            None => items.push((code, item)),
        };
        if !*MENU_IS_CLEARED.read().unwrap() {
            for class in Self::get_cms_classes(None, Sort::MenuPriority) {
                if let Some(item) = Self::menuitem_for_controller(class, engine) {
                    set(&mut items, Self::get_menu_code(class.class), item);
                }
            }
        }
        for change in MENU_ITEM_CHANGES.read().unwrap().iter() {
            match change {
                Change::Add(code, item) => set(&mut items, code.clone(), item.clone()),
                Change::AddController(class) => {
                    if let Some(item) = Self::menuitem_for_controller(class, engine) {
                        set(&mut items, Self::get_menu_code(class.class), item);
                    }
                }
                Change::Remove(code) => items.retain(|(c, _)| c != code),
            }
        }
        // array_multisort($menuPriority, SORT_DESC, $menuTitle, SORT_ASC, $menuItems)
        items.sort_by(|a, b| {
            b.1.priority.partial_cmp(&a.1.priority).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.1.title.cmp(&b.1.title))
        });
        items
    }

    /// CMSMenu::get_viewable_menu_items(): items whose controller the member can view
    pub fn get_viewable_menu_items(member: Option<&Member>, engine: &Engine) -> Vec<(String, CMSMenuItem)> {
        Self::get_menu_items(engine)
            .into_iter()
            .filter(|(_, item)| match item.controller.and_then(admin_controller::get) {
                Some(c) => c.can_view(member),
                None => true,
            })
            .collect()
    }
}
