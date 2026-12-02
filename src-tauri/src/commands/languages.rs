use crate::tutor::language::{self, LanguageInfo};

/// The target languages Yappa supports (one per `LanguagePack`), for the
/// "add a language" picker. Not the learner's languages: see
/// `learner_languages`.
#[tauri::command]
pub fn list_languages() -> Vec<LanguageInfo> {
    language::list()
}
