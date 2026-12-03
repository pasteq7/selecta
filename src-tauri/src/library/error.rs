//! The library's error: a message for the person, plus the few facts code decides on.
//!
//! Most errors only travel to the UI as text, so `Error` converts to and from `String` freely.
//! What callers decide on is typed instead of read from the text: [`Error::is_busy`],
//! [`Error::is_network`], [`Error::is_not_found`], [`Error::is_stale`] and [`Error::os_error`].
//! The UI gets the kind as the fault's [`Error::code`].
use serde::{Serialize, Serializer};
use std::{any::Any, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    message: String,
    kind: Kind,
    os_error: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Other,
    Busy,
    Network,
    NotFound,
    Stale,
}

impl Error {
    fn new(message: String, kind: Kind) -> Self {
        Self {
            message,
            kind,
            os_error: None,
        }
    }
    /// A request that failed in transit (timeout, connection, interrupted body); worth one retry.
    pub fn network(message: impl Into<String>) -> Self {
        Self::new(message.into(), Kind::Network)
    }
    /// A lookup that worked but found nothing.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(message.into(), Kind::NotFound)
    }
    /// The library changed since the revision the request was made against; reload and ask again.
    pub fn stale(message: impl Into<String>) -> Self {
        Self::new(message.into(), Kind::Stale)
    }
    /// A file error, keeping the Windows error code of the I/O error behind it, if any.
    pub fn file(e: &(dyn std::error::Error + 'static)) -> Self {
        Self {
            os_error: os_error(e),
            ..Self::new(e.to_string(), Kind::Other)
        }
    }
    /// SQLite reported the database (or a table) locked by another connection. Nothing was
    /// written, so the operation can be retried.
    pub fn is_busy(&self) -> bool {
        self.kind == Kind::Busy
    }
    pub fn is_network(&self) -> bool {
        self.kind == Kind::Network
    }
    pub fn is_not_found(&self) -> bool {
        self.kind == Kind::NotFound
    }
    pub fn is_stale(&self) -> bool {
        self.kind == Kind::Stale
    }
    /// The `code` the UI receives with the message, so it can decide without reading the text.
    pub fn code(&self) -> &'static str {
        match self.kind {
            Kind::Busy => "BUSY",
            Kind::Network => "NETWORK",
            Kind::NotFound => "NOT_FOUND",
            Kind::Stale => "STALE",
            Kind::Other => "NATIVE",
        }
    }
    /// The Windows error code (`ERROR_*`) of the underlying I/O error, when there was one.
    pub fn os_error(&self) -> Option<i32> {
        self.os_error
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    /// The same error, with `prefix` in front of its message.
    pub fn context(self, prefix: impl std::fmt::Display) -> Self {
        Self {
            message: format!("{prefix}{}", self.message),
            ..self
        }
    }
}

/// Converts any error for a library `Result`. SQLite busy/locked errors and I/O error codes
/// are kept; everything else becomes its message.
pub(crate) fn err<E: fmt::Display + 'static>(e: E) -> Error {
    let any = &e as &dyn Any;
    if let Some(sqlite) = any.downcast_ref::<rusqlite::Error>() {
        let kind = if is_busy(sqlite) {
            Kind::Busy
        } else {
            Kind::Other
        };
        return Error::new(e.to_string(), kind);
    }
    if let Some(io) = any.downcast_ref::<std::io::Error>() {
        return Error::file(io);
    }
    if let Some(error) = any.downcast_ref::<Error>() {
        return error.clone();
    }
    Error::new(e.to_string(), Kind::Other)
}

fn is_busy(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

fn os_error(e: &(dyn std::error::Error + 'static)) -> Option<i32> {
    let mut next = Some(e);
    while let Some(e) = next {
        if let Some(code) = e
            .downcast_ref::<std::io::Error>()
            .and_then(|io| io.raw_os_error())
        {
            return Some(code);
        }
        next = e.source();
    }
    None
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        err(e)
    }
}
impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::new(message, Kind::Other)
    }
}
impl From<&str> for Error {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}
impl From<Error> for String {
    fn from(e: Error) -> Self {
        e.message
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}
/// Stored as its message, as error columns always were.
impl rusqlite::ToSql for Error {
    fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
        Ok(self.message.as_str().into())
    }
}
impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn locked_pair() -> (Connection, Connection, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("selecta-error-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("busy.sqlite3");
        let holder = Connection::open(&path).unwrap();
        holder
            .execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE t(x); BEGIN IMMEDIATE;")
            .unwrap();
        let other = Connection::open(&path).unwrap();
        other.busy_timeout(std::time::Duration::ZERO).unwrap();
        (holder, other, dir)
    }

    #[test]
    fn sqlite_lock_errors_are_busy_and_others_are_not() {
        let (holder, other, dir) = locked_pair();
        let busy = err(other.execute("INSERT INTO t VALUES(1)", []).unwrap_err());
        assert!(busy.is_busy(), "{busy}");
        let missing = err(other.execute("INSERT INTO nope VALUES(1)", []).unwrap_err());
        assert!(!missing.is_busy(), "{missing}");
        drop((holder, other));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn text_that_mentions_busy_or_locked_is_not_busy() {
        for text in [
            "The library is busy with a scan",
            "D:\\Music\\locked\\busy album",
            "database is locked",
        ] {
            assert!(!Error::from(text).is_busy(), "{text}");
            assert!(!err(text).is_busy(), "{text}");
        }
    }

    #[test]
    fn io_error_codes_are_kept_through_wrapping_errors() {
        // ERROR_SHARING_VIOLATION, as when another program has the file open.
        let io = std::io::Error::from_raw_os_error(32);
        assert_eq!(err(io).os_error(), Some(32));
        #[derive(Debug)]
        struct Wrapper(std::io::Error);
        impl fmt::Display for Wrapper {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "could not save: {}", self.0)
            }
        }
        impl std::error::Error for Wrapper {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&self.0)
            }
        }
        let wrapped = Wrapper(std::io::Error::from_raw_os_error(5));
        assert_eq!(Error::file(&wrapped).os_error(), Some(5));
        assert_eq!(Error::from("os error 32").os_error(), None);
    }

    #[test]
    fn each_kind_has_its_ui_code_and_keeps_it_with_context() {
        assert_eq!(Error::stale("Library changed").code(), "STALE");
        assert_eq!(Error::not_found("No matching tracks").code(), "NOT_FOUND");
        assert_eq!(Error::from("Library changed; refresh").code(), "NATIVE");
        let network = Error::network("Provider request timed out").context("Deezer catalog: ");
        assert!(network.is_network());
        assert_eq!(network.code(), "NETWORK");
        assert_eq!(
            network.message(),
            "Deezer catalog: Provider request timed out"
        );
    }

    #[test]
    fn converts_to_and_from_text_unchanged() {
        let e = Error::from("Track was removed");
        assert_eq!(e.to_string(), "Track was removed");
        assert_eq!(String::from(e.clone()), "Track was removed");
        assert_eq!(serde_json::to_value(&e).unwrap(), "Track was removed");
    }
}
