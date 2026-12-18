use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid value: {0}")]
    InvalidValue(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid backup: {0}")]
    InvalidBackup(String),
    #[error("parse error: {0}")]
    Parse(String),
}
