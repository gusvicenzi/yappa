//! API keys in the OS keychain (macOS Keychain, Windows Credential Manager)
//! through `keyring`. Keys never go to the settings table, files, logs or
//! the UI: the UI only learns whether one is stored.
//!
//! These calls block (the OS may even show an access prompt), so async code
//! runs them in `spawn_blocking`. Each key is read from the keychain once per
//! run and then served from memory: macOS asks for the password on every read
//! by a binary it doesn't trust yet (a test, or a freshly rebuilt dev app).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use crate::error::{AppError, AppResult};

/// Keys already read this run (`None` = there is none). `set` and `delete`
/// keep it current. Rust note: a `static` is one value for the whole program,
/// like a module-level variable in TS; `LazyLock` builds it on first use and
/// the `Mutex` makes it safe to share between threads.
static CACHE: LazyLock<Mutex<HashMap<&'static str, Option<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Keychain "service" every Yappa key is filed under (the bundle id).
const SERVICE: &str = "dev.yappa.app";

/// Google Cloud Text-to-Speech (M8).
pub const GOOGLE_TTS: &str = "google-tts";

/// Providers that may store a key; anything else is refused, so the UI
/// can't write arbitrary keychain entries.
pub const PROVIDERS: &[&str] = &[GOOGLE_TTS];

/// `provider` as its `'static` id from `PROVIDERS`, or an error.
fn known(provider: &str) -> AppResult<&'static str> {
    PROVIDERS
        .iter()
        .copied()
        .find(|p| *p == provider)
        .ok_or_else(|| AppError::Invalid(format!("unknown key provider '{provider}'")))
}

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
    let id = known(provider)?;
    // The lock is held across the keychain read: a second caller waits and
    // then finds the answer here, instead of raising a prompt of its own.
    let mut cache = CACHE.lock().unwrap();
    if let Some(cached) = cache.get(id) {
        return Ok(cached.clone());
    }
    let key = match entry(id)?.get_password() {
        Ok(key) => Some(key),
        Err(keyring::Error::NoEntry) => None,
        // Not cached: a cancelled prompt shouldn't stick for the whole run.
        Err(e) => return Err(keychain_err(e)),
    };
    cache.insert(id, key.clone());
    Ok(key)
}

/// Store (or replace) a key. Surrounding whitespace from a paste is dropped.
pub fn set(provider: &str, key: &str) -> AppResult<()> {
    let key = key.trim();
    if key.is_empty() {
        return Err(AppError::Invalid("the API key is empty".into()));
    }
    let id = known(provider)?;
    entry(id)?.set_password(key).map_err(keychain_err)?;
    CACHE.lock().unwrap().insert(id, Some(key.to_string()));
    Ok(())
}

/// Remove a key; removing one that isn't there is fine.
pub fn delete(provider: &str) -> AppResult<()> {
    let id = known(provider)?;
    match entry(id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(e) => return Err(keychain_err(e)),
    }
    CACHE.lock().unwrap().insert(id, None);
    Ok(())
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
