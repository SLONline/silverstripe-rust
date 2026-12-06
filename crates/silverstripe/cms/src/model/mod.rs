//! `SilverStripe\CMS\Model` – SiteTree (+ Page, ErrorPage, RedirectorPage, VirtualPage) records of the current stage.
//! The SiteTree record and its store are in `site_tree.rs` (re-exported here).

pub mod redirector_page;
pub mod redirector_page_controller;
pub mod current_record_identifier;
pub mod site_tree;
/// parts of SiteTree, inline in site_tree.rs
pub use site_tree::{site_tree_cms_fields, site_tree_dependent_pages, site_tree_history, site_tree_settings_fields};
pub mod site_tree_archive_extension;
pub mod site_tree_link;
pub mod site_tree_link_tracking;
pub mod site_tree_link_tracking_parser;
pub mod virtual_page;

pub use site_tree::{SiteTree, SiteTreeStore, HOMEPAGE_LINK};
