//! `SilverStripe\ORM\Search\FulltextSearchable`: the extension that adds a `SearchFields` fulltext index to
//! SiteTree and File, and enable(), which applies it and the CMS's ContentControllerSearchExtension (the
//! `SearchForm` of every page). A site turns it on in its _config.php; the Rust app calls [`enable`].

use std::sync::RwLock;

use crate::orm::data_object_schema::DataObjectSchema;

/// The PHP class name `SilverStripe\ORM\Search\FulltextSearchable`.
pub const CLASS: &str = "SilverStripe\\ORM\\Search\\FulltextSearchable";
const SITE_TREE: &str = "SilverStripe\\CMS\\Model\\SiteTree";
const FILE: &str = "SilverStripe\\Assets\\File";

/// enable(): the default search columns of the supported classes
const DEFAULT_COLUMNS: &[(&str, &[&str])] = &[(SITE_TREE, &["Title", "MenuTitle", "Content", "MetaDescription"]), (FILE, &["Name", "Title"])];

/// (class, search fields) the extension is applied to; `FulltextSearchable::$searchable_classes`
struct State {
    applied: Vec<(String, Vec<String>)>,
    searchable_classes: Option<Vec<String>>,
}

static STATE: RwLock<State> = RwLock::new(State { applied: Vec::new(), searchable_classes: None });

/// FulltextSearchable::enable($searchableClasses = [SiteTree::class, File::class])
pub fn enable(searchable_classes: &[&str]) -> Result<(), String> {
    let mut st = STATE.write().unwrap();
    for class in searchable_classes {
        // class_exists()
        if DataObjectSchema::spec(class).is_none() {
            continue;
        }
        let Some((_, columns)) = DEFAULT_COLUMNS.iter().find(|(c, _)| c == class) else {
            return Err(format!("FulltextSearchable::enable() I don't know the default search columns for class '{class}'"));
        };
        if !st.applied.iter().any(|(c, _)| c == class) {
            st.applied.push((class.to_string(), columns.iter().map(|s| s.to_string()).collect()));
        }
    }
    st.searchable_classes = Some(searchable_classes.iter().map(|s| s.to_string()).collect());
    Ok(())
}

/// enable() with its default classes
pub fn enable_default() -> Result<(), String> {
    enable(&[SITE_TREE, FILE])
}

/// FulltextSearchable::get_searchable_classes() (None before enable())
pub fn get_searchable_classes() -> Option<Vec<String>> {
    STATE.read().unwrap().searchable_classes.clone()
}

/// enable() was called: ContentController has ContentControllerSearchExtension
pub fn is_enabled() -> bool {
    STATE.read().unwrap().searchable_classes.is_some()
}

/// get_extra_config(): the `SearchFields` fulltext index columns of the class the extension is applied to
/// (uninherited config)
pub fn search_fields(class: &str) -> Option<Vec<String>> {
    STATE.read().unwrap().applied.iter().find(|(c, _)| c == class).map(|(_, f)| f.clone())
}
