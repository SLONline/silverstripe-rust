//! `SilverStripe\Versioned\Dev\VersionedTestSessionExtension`: the URLs a TestSession requests keep the
//! reading mode stored in its session (`readingMode`), as VersionedStateExtension::updateLink() adds it.

use framework::orm::versioned_archive::ArchiveMode;

use crate::reading_mode::ReadingMode;
use crate::versioned as v;
use crate::Stage;

/// `VersionedTestSessionExtension` (Extension of TestSession).
pub struct VersionedTestSessionExtension;

impl VersionedTestSessionExtension {
    /// updateLink(&$url): the session's reading mode (`readingMode`) added to the URL
    pub fn update_link(reading_mode: Option<&str>, url: String) -> String {
        let Some(mode) = reading_mode.filter(|m| !m.is_empty() && *m != "0") else { return url };
        // VersionedStateExtension::updateLink() with the session's reading mode
        if ReadingMode::to_data_query_params(mode).ok().flatten().is_none() {
            return url;
        }
        let stage = if v::get_stage(mode).as_deref() == Some(crate::reading_mode::LIVE) { Stage::Live } else { Stage::Draft };
        let archive = v::current_archived_date(mode).map(|date| ArchiveMode {
            date,
            stage: if v::current_archived_stage(mode) == crate::reading_mode::LIVE { Stage::Live } else { Stage::Draft },
        });
        crate::versioned_state_extension::update_link(stage, archive.as_ref(), url)
    }

    /// updateGetURL(&$link)
    pub fn update_get_url(reading_mode: Option<&str>, link: String) -> String {
        Self::update_link(reading_mode, link)
    }

    /// updatePostURL(&$link): Default to same as http get
    pub fn update_post_url(reading_mode: Option<&str>, link: String) -> String {
        Self::update_link(reading_mode, link)
    }
}
