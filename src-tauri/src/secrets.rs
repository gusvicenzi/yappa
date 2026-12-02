//! API keys in the OS keychain (macOS Keychain, Windows Credential Manager)
//! through `keyring`. Keys never go to the settings table, files, logs or
//! the UI: the UI only learns whether one is stored.
//!
//! These calls block (the OS may even show an access prompt), so async code
//! runs them in `spawn_blocking`.

use crate::error::{AppError, AppResult};

/// Keychain "service" every Yappa key is filed under (the bundle id).
const SERVICE: &str = "dev.yappa.app";

/// Google Cloud Text-to-Speech (M8).
pub const GOOGLE_TTS: &str = "google-tts";

/// Providers that may store a key; anything else is refused, so the UI
/// can't write arbitrary keychain entries.
pub const PROVIDERS: &[&str] = &[GOOGLE_TTS];

fn entry(provider: &str) -> AppResult<keyring::Entry> {
    if !PROVIDERS.contains(&provider) {
        return Err(AppError::Invalid(format!(
            "unknown key provider '{provider}'"
        )));
    }
    keyring::Entry::new(SERVICE, provider).map_err(keychain_err)
}

/// The stored key, or `None` when there isn't one.
pub fn get(provider: &str) -> AppResult<Option<String>> {
    match entry(provider)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(keychain_err(e)),
    }
}

/// Store (or replace) a key. Surrounding whitespace from a paste is dropped.
pub fn set(provider: &str, key: &str) -> AppResult<()> {
    let key = key.trim();
    if key.is_empty() {
        return Err(AppError::Invalid("the API key is empty".into()));
    }
    entry(provider)?.set_password(key).map_err(keychain_err)
}

/// Remove a key; removing one that isn't there is fine.
pub fn delete(provider: &str) -> AppResult<()> {
    match entry(provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(keychain_err(e)),
    }
}

fn keychain_err(e: keyring::Error) -> AppError {
    AppError::Engine {
        engine: "keychain".into(),
        message: e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_providers_are_refused() {
        assert_eq!(get("other").unwrap_err().kind(), "invalid");
        assert_eq!(set("other", "k").unwrap_err().kind(), "invalid");
    }

    #[test]
    fn empty_keys_are_refused() {
        assert_eq!(set(GOOGLE_TTS, "  ").unwrap_err().kind(), "invalid");
    }

    /// Writes, reads and removes a real keychain entry under a test provider
    /// id. macOS may ask for access the first time:
    /// `cargo test live_keychain -- --ignored`
    #[test]
    #[ignore]
    fn live_keychain() {
        let e = keyring::Entry::new(SERVICE, "yappa-test").unwrap();
        e.set_password("secret").unwrap();
        assert_eq!(e.get_password().unwrap(), "secret");
        e.delete_credential().unwrap();
        assert!(matches!(e.get_password(), Err(keyring::Error::NoEntry)));
    }
}
