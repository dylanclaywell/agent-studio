use serde::{Serialize, Serializer};

/// The single error type returned by backend operations and Tauri commands.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    /// A git command failed. The message includes git's stderr.
    #[error("{0}")]
    Git(String),

    /// The request was understood but cannot be carried out (bad path, duplicate, etc.).
    #[error("{0}")]
    Invalid(String),
}

// Tauri sends command errors to the frontend as JSON, so the error is serialized as its message.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
