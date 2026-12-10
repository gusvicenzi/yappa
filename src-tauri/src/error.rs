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

    #[error("{0} not found")]
    NotFound(String),

    #[error("invalid input: {0}")]
    Invalid(String),

    /// An engine (LLM/STT/TTS) failed or is unavailable.
    #[allow(dead_code)] // first used by OllamaProvider (M1)
    #[error("{engine}: {message}")]
    Engine { engine: String, message: String },

    /// A problem the learner can fix, which the UI explains in its own
    /// language (M15).
    #[error("{0}")]
    User(#[from] UserError),
}

/// Problems the learner can do something about. The UI gets a `code` and
/// `params` and writes the sentence in the interface language
/// (`src/i18n/*`, `errors`); `Display` is the English text, for logs and as
/// the UI's fallback. Language params are codes ("pt-BR"), so the UI can
/// name the language itself.
///
/// Rust note: `tag`/`content` make serde write each variant as
/// `{ "code": "noTutorModel", "params": { ... } }`, a TS discriminated
/// union; a variant without fields has no `params`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(
    tag = "code",
    content = "params",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UserError {
    #[error("Ollama isn't running at {url}. Open the Ollama app or run `ollama serve`.")]
    OllamaNotRunning { url: String },

    #[error(
        "Can't reach Ollama at {url}. Check the address in Settings → Models → Advanced, and that \
         Ollama on that computer accepts network connections (OLLAMA_HOST=0.0.0.0).{}",
        if *local_network { " Also allow Yappa in System Settings → Privacy & Security → Local Network." } else { "" }
    )]
    OllamaUnreachable {
        url: String,
        /// macOS: the Local Network permission may be what blocks it.
        local_network: bool,
    },

    #[error("Ollama address: {}", problem.english())]
    OllamaAddress { problem: AddressProblem },

    #[error("Pick a model in Settings first.")]
    NoTutorModel,

    #[error("The model returned an empty reply.")]
    EmptyReply,

    #[error(
        "To talk in {}, download the speech model \"{model}\" in Settings → Speech recognition.",
        english_name(language)
    )]
    SpeechModelMissing { language: String, model: String },

    #[error("The speech model '{model}' isn't downloaded yet. Download it in Settings.")]
    SpeechModelNotDownloaded { model: String },

    #[error("Download the voice detection model in Settings to use hands-free mode.")]
    VadModelMissing,

    #[error(
        "No voice for {} yet: the \"{engine}\" voice engine isn't available. Replies are shown as text.",
        english_name(language)
    )]
    VoiceEngineUnavailable { language: String, engine: String },

    #[error(
        "No voice for {} yet: {engine} only speaks other languages. Replies are shown as text.",
        english_name(language)
    )]
    VoiceEngineOtherLanguages { language: String, engine: String },

    #[error(
        "The speech model '{model}' isn't installed in Ollama. Run `ollama pull {model}`.{}",
        if *non_commercial { " Its license (CC BY-NC 4.0) allows non-commercial use only." } else { "" }
    )]
    PhononModelMissing { model: String, non_commercial: bool },

    #[error("Add a Google Cloud API key in Settings → Models to use Google voices.")]
    GoogleKeyMissing,

    #[error("Google rejected the API key. Check it in Settings → Models.")]
    GoogleKeyRejected,

    #[error(
        "The Cloud Text-to-Speech API isn't enabled for this key's Google Cloud project. Enable it \
         in the Google Cloud console (APIs & Services → Library)."
    )]
    GoogleApiDisabled,

    #[error("Google's quota for this key is used up. Try again later.")]
    GoogleQuota,

    #[error("Couldn't reach Google Cloud. Check your internet connection.")]
    GoogleOffline,

    #[error("Google has no {} voice for Yappa yet.", english_name(language))]
    GoogleNoVoice { language: String },

    #[error("No microphone found.")]
    MicrophoneNotFound,

    #[error("Couldn't open the microphone: {detail}")]
    MicrophoneFailed { detail: String },

    #[error("The download failed: {detail}")]
    DownloadFailed { detail: String },

    #[error("The downloaded file is corrupted. Try again.")]
    DownloadCorrupted,

    #[error("Choose a native language other than the one you practice to see translations.")]
    TranslationNeedsNativeLanguage,

    #[error("The translation took too long and was stopped.")]
    TranslationTimeout,

    #[error("The model didn't give a usable translation.")]
    TranslationFailed,
}

/// What's wrong with an Ollama address typed in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AddressProblem {
    /// Not an address at all.
    Format,
    /// Not http:// or https://.
    Scheme,
    /// Has a user name or password.
    Credentials,
    /// Has a `?query` or `#fragment`.
    Query,
    /// The scheme can't take a port.
    Port,
}

impl AddressProblem {
    fn english(self) -> &'static str {
        match self {
            Self::Format => "use an IP or name and a port, like 192.168.1.50:11434",
            Self::Scheme => "it must start with http:// or https://",
            Self::Credentials => "remove the user name and password",
            Self::Query => "remove everything from the ? or # on",
            Self::Port => "it can't have a port",
        }
    }
}

/// "Portuguese" for "pt-BR", for the English fallback text.
fn english_name(code: &str) -> &str {
    crate::tutor::language::pack(code).map_or(code, |p| p.name)
}

impl UserError {
    /// The `kind` the UI gets: "invalid" for settings the learner must
    /// change, "engine" for a service or device that failed.
    fn kind(&self) -> &'static str {
        match self {
            Self::OllamaNotRunning { .. }
            | Self::OllamaUnreachable { .. }
            | Self::EmptyReply
            | Self::GoogleQuota
            | Self::GoogleOffline
            | Self::MicrophoneNotFound
            | Self::MicrophoneFailed { .. }
            | Self::DownloadFailed { .. }
            | Self::DownloadCorrupted
            | Self::TranslationTimeout
            | Self::TranslationFailed => "engine",
            _ => "invalid",
        }
    }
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
            AppError::User(e) => e.kind(),
        }
    }
}

/// An error as the UI gets it: `{ kind, message }`, plus `code` and
/// `params` for a `UserError`. Also sent inside other payloads (the LLM
/// status, voice info, `tts://error`).
///
/// Rust note: `#[serde(flatten)]` writes the `UserError`'s own fields next
/// to `kind` and `message` instead of nesting them, like `{ ...a, ...b }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ErrorPayload {
    pub kind: &'static str,
    pub message: String,
    #[serde(flatten)]
    pub user: Option<UserError>,
}

impl From<&AppError> for ErrorPayload {
    fn from(e: &AppError) -> Self {
        Self {
            kind: e.kind(),
            message: e.to_string(),
            user: match e {
                AppError::User(u) => Some(u.clone()),
                _ => None,
            },
        }
    }
}

/// Tauri commands must return errors that implement `Serialize`.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ErrorPayload::from(self).serialize(serializer)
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
        assert!(json.get("code").is_none());
    }

    #[test]
    fn user_errors_send_a_code_and_params() {
        let err = AppError::from(UserError::SpeechModelMissing {
            language: "pt-BR".into(),
            model: "Whisper small".into(),
        });
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["kind"], "invalid");
        assert_eq!(json["code"], "speechModelMissing");
        assert_eq!(json["params"]["language"], "pt-BR");
        assert_eq!(json["params"]["model"], "Whisper small");
        assert_eq!(
            json["message"],
            "To talk in Portuguese, download the speech model \"Whisper small\" in Settings → Speech recognition."
        );

        let json = serde_json::to_value(AppError::from(UserError::NoTutorModel)).unwrap();
        assert_eq!(json["code"], "noTutorModel");
        assert!(json.get("params").is_none(), "{json}");

        let json = serde_json::to_value(AppError::from(UserError::OllamaUnreachable {
            url: "http://192.168.1.50:11434".into(),
            local_network: true,
        }))
        .unwrap();
        assert_eq!(json["kind"], "engine");
        assert_eq!(json["params"]["localNetwork"], true);

        let json = serde_json::to_value(AppError::from(UserError::OllamaAddress {
            problem: AddressProblem::Credentials,
        }))
        .unwrap();
        assert_eq!(json["params"]["problem"], "credentials");
    }
}
