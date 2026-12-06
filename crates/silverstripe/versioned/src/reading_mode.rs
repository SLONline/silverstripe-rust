//! `SilverStripe\Versioned\ReadingMode`: converts the reading mode string (`Stage.<stage>`,
//! `Archive.<date>.<stage>`) to and from the DataQuery params and the URL query string.

use framework::php_ops::strtotime;

/// Versioned::DRAFT
pub const DRAFT: &str = "Stage";
/// Versioned::LIVE
pub const LIVE: &str = "Live";

/// `ReadingMode`.
pub struct ReadingMode;

impl ReadingMode {
    /// ReadingMode::toDataQueryParams(): the DataQuery params of a reading mode (None: empty or unsupported
    /// mode; Err: InvalidArgumentException of validateStage())
    pub fn to_data_query_params(mode: &str) -> Result<Option<Vec<(String, String)>>, String> {
        if php_empty(mode) {
            return Ok(None);
        }
        let parts: Vec<&str> = mode.split('.').collect();
        match parts[0] {
            "Archive" => {
                let archive_stage = parts.get(2).copied().unwrap_or(DRAFT);
                Self::validate_stage(archive_stage)?;
                Ok(Some(vec![
                    ("Versioned.mode".to_string(), "archive".to_string()),
                    ("Versioned.date".to_string(), parts.get(1).copied().unwrap_or_default().to_string()),
                    ("Versioned.stage".to_string(), archive_stage.to_string()),
                ]))
            }
            "Stage" => {
                // `$parts[1]` of "Stage" alone is null (Undefined array key): not a valid stage
                Self::validate_stage(parts.get(1).copied().unwrap_or_default())?;
                Ok(Some(vec![
                    ("Versioned.mode".to_string(), "stage".to_string()),
                    ("Versioned.stage".to_string(), parts[1].to_string()),
                ]))
            }
            _ => Ok(None),
        }
    }

    /// ReadingMode::fromDataQueryParams(): the reading mode of DataQuery params
    pub fn from_data_query_params(params: &[(String, String)]) -> Option<String> {
        let get = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        let mode = get("Versioned.mode").filter(|m| !php_empty(m))?;
        match mode {
            "archive" => Some(format!(
                "Archive.{}.{}",
                get("Versioned.date").unwrap_or_default(),
                get("Versioned.stage").unwrap_or_default()
            )),
            "stage" => Some(format!("Stage.{}", get("Versioned.stage").unwrap_or_default())),
            _ => None,
        }
    }

    /// ReadingMode::fromQueryString(): the reading mode of a query string or of parsed query vars (`$_GET`,
    /// a later duplicate key wins as in parse_str())
    pub fn from_query_string(query: &[(String, String)]) -> Option<String> {
        if query.is_empty() {
            return None;
        }
        let get = |k: &str| query.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        let now = chrono::Local::now().naive_local();
        // Check date
        let archive_date = get("archiveDate").filter(|d| strtotime(d, now).is_some());
        // Check stage (ignore invalid stages)
        let stage = match get("stage") {
            Some(s) if s.eq_ignore_ascii_case(DRAFT) => Some(DRAFT),
            Some(s) if s.eq_ignore_ascii_case(LIVE) => Some(LIVE),
            _ => None,
        };
        if let Some(date) = archive_date {
            // Stage defaults to draft archive
            return Some(format!("Archive.{date}.{}", stage.unwrap_or(DRAFT)));
        }
        stage.map(|s| format!("Stage.{s}"))
    }

    /// ReadingMode::fromQueryString() of a query string (`parse_str()`)
    pub fn from_query_string_str(query: &str) -> Option<String> {
        Self::from_query_string(&framework::control::parse_query(query))
    }

    /// ReadingMode::toQueryString(): the query vars of a reading mode
    pub fn to_query_string(mode: &str) -> Result<Option<Vec<(String, String)>>, String> {
        if php_empty(mode) {
            return Ok(None);
        }
        let parts: Vec<&str> = mode.split('.').collect();
        match parts[0] {
            "Archive" => {
                let archive_stage = parts.get(2).copied().unwrap_or(DRAFT);
                Self::validate_stage(archive_stage)?;
                Ok(Some(vec![
                    ("archiveDate".to_string(), parts.get(1).copied().unwrap_or_default().to_string()),
                    ("stage".to_string(), archive_stage.to_string()),
                ]))
            }
            "Stage" => {
                Self::validate_stage(parts.get(1).copied().unwrap_or_default())?;
                Ok(Some(vec![("stage".to_string(), parts[1].to_string())]))
            }
            _ => Ok(None),
        }
    }

    /// ReadingMode::validateStage(): Err with the InvalidArgumentException message for a stage that is
    /// neither Live nor Stage
    pub fn validate_stage(stage: &str) -> Result<(), String> {
        if stage == LIVE || stage == DRAFT {
            Ok(())
        } else {
            Err(format!("Invalid stage name \"{stage}\""))
        }
    }
}

/// PHP empty() of a string
fn php_empty(s: &str) -> bool {
    s.is_empty() || s == "0"
}
