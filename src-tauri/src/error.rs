//! App-wide error type.
//!
//! Rust note: `thiserror` derives `std::error::Error` + `Display` from the
//! `#[error(...)]` attributes, so each variant is like a typed `Error` subclass.
//! `#[from]` lets the `?` operator convert library errors into `AppError`
//! automatically (similar to `catch (e) { throw new AppError(e) }`).

use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Tauri error: {0}")]
    Tauri(#[from] tauri::Error),

    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),

    #[error("database migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),

    #[allow(dead_code)] // first used by session commands (M1)
    #[error("{0} not found")]
    NotFound(String),

    #[error("invalid input: {0}")]
    Invalid(String),

    /// An engine (LLM/STT/TTS) failed or is unavailable.
    #[allow(dead_code)] // first used by OllamaProvider (M1)
    #[error("{engine}: {message}")]
    Engine { engine: String, message: String },
}

impl AppError {
    /// Stable machine-readable tag for the UI (`error.kind` in TS).
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::Io(_) => "io",
            AppError::Json(_) => "json",
            AppError::Tauri(_) => "tauri",
            AppError::Db(_) | AppError::Migrate(_) => "db",
            AppError::NotFound(_) => "not_found",
            AppError::Invalid(_) => "invalid",
            AppError::Engine { .. } => "engine",
        }
    }
}

/// Tauri commands must return errors that implement `Serialize`.
/// We send `{ kind, message }` to the frontend.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

/// Shorthand used across the crate: `AppResult<T>` = `Result<T, AppError>`.
pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_kind_and_message() {
        let err = AppError::NotFound("session".into());
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["kind"], "not_found");
        assert_eq!(json["message"], "session not found");
    }
}
