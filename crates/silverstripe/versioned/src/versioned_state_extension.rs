//! `SilverStripe\Versioned\VersionedStateExtension` (versioned/src/VersionedStateExtension.php)

use framework::control::{build_query, join_links, parse_query};
use framework::orm::versioned_archive::ArchiveMode;

use crate::Stage;

/// VersionedStateExtension::updateLink() – `?stage=Stage` while reading the draft site,
/// `?archiveDate=<date>&stage=<stage>` in the archive mode (ReadingMode::toQueryString())
pub fn update_link(stage: Stage, archive: Option<&ArchiveMode>, link: String) -> String {
    if stage != Stage::Draft && archive.is_none() {
        return link;
    }
    // Skip if link already contains reading mode (hasVersionedQuery(): ReadingMode::fromQueryString())
    if let Some((_, q)) = link.split_once('?') {
        if crate::reading_mode::ReadingMode::from_query_string(&parse_query(q)).is_some() {
            return link;
        }
    }
    match archive {
        Some(a) => {
            let stage = if a.stage == Stage::Live { "Live" } else { "Stage" };
            join_links(&[&link, &format!("?{}", build_query(&[("archiveDate".into(), a.date.clone()), ("stage".into(), stage.into())]))])
        }
        None => join_links(&[&link, "?stage=Stage"]),
    }
}
