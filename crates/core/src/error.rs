use thiserror::Error;

#[derive(Debug, Error)]
pub enum BackupError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("WalkDir error: {0}")]
    WalkDir(#[from] walkdir::Error),

    #[error("Invalid protobuf wire data: {0}")]
    Protobuf(String),

    #[error("Archive integrity error: {0}")]
    Integrity(String),

    #[error("Encryption/decryption error: {0}")]
    Crypto(String),

    #[error("Antigravity App is currently running ({0}). Close Antigravity before restoring.")]
    AppRunning(String),

    #[error("Path resolution error: {0}")]
    Path(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Cloud / Google Drive error: {0}")]
    Cloud(String),
}

pub type Result<T> = std::result::Result<T, BackupError>;
