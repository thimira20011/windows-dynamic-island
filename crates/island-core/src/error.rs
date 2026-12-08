//! Domain error definitions for `island-core`.

use thiserror::Error;

/// Convenience result alias for `island-core` operations.
pub type Result<T> = std::result::Result<T, IslandError>;

/// Recoverable domain and persistence errors returned across the core boundary.
#[derive(Debug, Error)]
pub enum IslandError {
    /// SQLite database error.
    #[error("database operation failed: {0}")]
    Database(#[from] rusqlite::Error),

    /// JSON serialization or deserialization failure.
    #[error("json codec failed: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Filesystem I/O failure.
    #[error("filesystem io failed: {0}")]
    Io(#[from] std::io::Error),

    /// Caller supplied an out-of-range or invalid input value.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// Outbound HTTP or API client error.
    #[error("network request failed: {0}")]
    Network(String),
}
