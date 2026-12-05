//! SilverStripe\Control\SessionHandler – the save handlers PHP's session module calls
//! (`SessionHandlerInterface` + `SessionUpdateTimestampHandlerInterface`)

pub mod abstract_session_handler;
pub mod cache_session_handler;
pub mod database_session_handler;
pub mod db_build_session_extension;
pub mod file_session_handler;

/// `SessionHandlerInterface` and `SessionUpdateTimestampHandlerInterface`
pub trait SessionHandlerInterface {
    /// open($path, $name)
    fn open(&mut self, path: &str, name: &str) -> bool;

    /// close()
    fn close(&mut self) -> bool;

    /// destroy($id)
    fn destroy(&mut self, id: &str) -> bool;

    /// gc($max_lifetime): the number of removed sessions, None for `false`
    fn gc(&mut self, max_lifetime: i64) -> Option<i64>;

    /// read($id): Err is a thrown exception, Ok(None) is `false`
    fn read(&mut self, id: &str) -> Result<Option<Vec<u8>>, String>;

    /// write($id, $data)
    fn write(&mut self, id: &str, data: &[u8]) -> bool;

    /// validateId($id)
    fn validate_id(&mut self, id: &str) -> bool;

    /// updateTimestamp($id, $data)
    fn update_timestamp(&mut self, id: &str, data: &[u8]) -> bool;

    /// `is_a($handler, DatabaseSessionHandler::class)` for DbBuildSessionExtension
    fn as_database_session_handler(&mut self) -> Option<&mut database_session_handler::DatabaseSessionHandler> {
        None
    }
}

/// DBDatetime::now()->getTimestamp()
pub(crate) fn now_timestamp() -> i64 {
    chrono::NaiveDateTime::parse_from_str(&crate::orm::db_now(), "%Y-%m-%d %H:%M:%S")
        .map(|d| d.and_utc().timestamp())
        .unwrap_or_else(|_| chrono::Utc::now().timestamp())
}

/// `Injector::inst()->get(LoggerInterface::class)->error($message)`
pub(crate) fn log_error(message: &str) {
    if crate::logging::has_null_handler() {
        return;
    }
    eprintln!("ERROR: {message}");
}
