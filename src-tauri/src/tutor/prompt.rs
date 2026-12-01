//! Builds the tutor's system prompt from the template in
//! `src-tauri/prompts/tutor_system_v1.md`.
//!
//! Rust note: `include_str!` embeds the file's text into the binary at
//! compile time (like importing a `.md?raw` file in Vite), so the shipped app
//! never reads prompt files from disk.

use crate::db::profiles::Profile;
use crate::error::{AppError, AppResult};
use crate::tutor::language;

const TUTOR_SYSTEM_V1: &str = include_str!("../../prompts/tutor_system_v1.md");

/// Version tag for the prompt, for logs and future A/B comparisons.
pub const TUTOR_PROMPT_VERSION: &str = "tutor_system_v1";

pub fn tutor_system_prompt(profile: &Profile) -> AppResult<String> {
    let target = language::pack(&profile.target_lang).ok_or_else(|| {
        AppError::Invalid(format!(
            "target language '{}' isn't supported yet",
            profile.target_lang
        ))
    })?;

    let native_language_line = match language::display_name(&profile.native_lang) {
        Some(name) if name != target.name => {
            format!("Their native language is {name}.")
        }
        _ => String::new(),
    };

    let prompt = TUTOR_SYSTEM_V1
        .replace("{{target_language}}", target.name)
        .replace("{{native_language_line}}", &native_language_line)
        .replace("{{cefr_level}}", &profile.cefr_level)
        .replace("{{level_guidance}}", level_guidance(&profile.cefr_level));

    // Collapse the gap left when an optional line is empty.
    Ok(prompt.replace(". \n", ".\n").trim().to_string())
}

/// How to adapt vocabulary and grammar to the learner's CEFR level.
fn level_guidance(cefr: &str) -> &'static str {
    match cefr {
        "A1" => {
            "Use very simple, common words and short present-tense sentences. Speak slowly and clearly, and ask simple yes/no or either/or questions."
        }
        "A2" => {
            "Use simple everyday vocabulary and short sentences. Stick to present, past and future with common verbs, and ask simple, concrete questions."
        }
        "B1" => {
            "Use everyday vocabulary with some less common words. Use a natural mix of tenses, and ask open questions about experiences, plans and opinions."
        }
        "B2" => {
            "Speak naturally, with varied vocabulary, some idioms and phrasal verbs, and more complex sentences. Ask questions that invite explanations and opinions."
        }
        "C1" | "C2" => {
            "Speak as you would with a fluent speaker: rich vocabulary, idioms, nuance and humor. Ask thought-provoking questions."
        }
        _ => "Match the learner's level based on how they write.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(native: &str, cefr: &str) -> Profile {
        Profile {
            id: "p".into(),
            display_name: "Learner".into(),
            native_lang: native.into(),
            target_lang: "en".into(),
            cefr_level: cefr.into(),
            created_at: String::new(),
        }
    }

    #[test]
    fn fills_all_placeholders() {
        let p = tutor_system_prompt(&profile("pt", "A2")).unwrap();
        assert!(!p.contains("{{"), "unfilled placeholder in:\n{p}");
        assert!(p.contains("practice speaking English"));
        assert!(p.contains("Their native language is Portuguese."));
        assert!(p.contains("level is A2"));
        assert!(p.contains("simple everyday vocabulary"));
    }

    #[test]
    fn omits_unknown_native_language() {
        let p = tutor_system_prompt(&profile("und", "B1")).unwrap();
        assert!(!p.contains("native language is"));
        assert!(!p.contains("English. \n"), "no dangling space");
    }

    #[test]
    fn keeps_the_spoken_reply_rules() {
        let p = tutor_system_prompt(&profile("es", "B2")).unwrap();
        for rule in [
            "one to three sentences",
            "End every reply with one question",
            "Do not correct",
            "plain text only",
            "No markdown",
        ] {
            assert!(p.contains(rule), "missing rule: {rule}");
        }
    }

    /// `cargo test print_prompt -- --nocapture` to eyeball the result.
    #[test]
    fn print_prompt() {
        println!("{}", tutor_system_prompt(&profile("pt", "B1")).unwrap());
    }

    #[test]
    fn rejects_unsupported_target_language() {
        let mut p = profile("en", "B1");
        p.target_lang = "xx".into();
        assert_eq!(tutor_system_prompt(&p).unwrap_err().kind(), "invalid");
    }
}
