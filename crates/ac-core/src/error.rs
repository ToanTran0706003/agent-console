use thiserror::Error;

/// Every failure `ac-core` can report. `to_string()` is what the UI shows.
#[derive(Error, Debug)]
pub enum CoreError {
    #[error("remote command deadline exceeded")]
    DeadlineExceeded,
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("git: {0}")]
    Git(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Process(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
