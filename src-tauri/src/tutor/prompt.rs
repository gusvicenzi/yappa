//! Builds system prompts from the templates in `src-tauri/prompts/`:
//! the tutor (`tutor_system_v1.md`) and correction analysis (`analysis_v1.md`).
//!
//! Rust note: `include_str!` embeds the file's text into the binary at
//! compile time (like importing a `.md?raw` file in Vite), so the shipped app
//! never reads prompt files from disk.

use serde::{Deserialize, Serialize};

use crate::db::profiles::Profile;
use crate::error::{AppError, AppResult};
use crate::tutor::analysis::KnownPattern;
use crate::tutor::language::{self, LanguagePack};

const TUTOR_SYSTEM_V1: &str = include_str!("../../prompts/tutor_system_v1.md");
const ANALYSIS_V1: &str = include_str!("../../prompts/analysis_v1.md");
const SESSION_SUMMARY_V1: &str = include_str!("../../prompts/session_summary_v1.md");

const TRANSLATE_MESSAGE_V1: &str = include_str!("../../prompts/translate_message_v1.md");
const TRANSLATE_WORD_V1: &str = include_str!("../../prompts/translate_word_v1.md");

/// Version tag for the prompt, for logs and future A/B comparisons.
pub const TUTOR_PROMPT_VERSION: &str = "tutor_system_v1";
pub const ANALYSIS_PROMPT_VERSION: &str = "analysis_v1";
pub const SUMMARY_PROMPT_VERSION: &str = "session_summary_v1";

/// Most of the learner's own pattern keys listed in the analysis prompt.
/// Keeps the prompt short; callers pass the most frequent ones first.
const MAX_LEARNER_PATTERNS: usize = 40;

/// Which language correction explanations and session summaries are written
/// in (setting `analysis.explanationLanguage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExplanationLanguage {
    /// The native language at A1–A2 (when it's known), the target language
    /// from B1 up, where reading it is good practice.
    #[default]
    Auto,
    /// Always the native language, or the target language when it's unknown.
    Native,
    /// Always the language being practiced.
    Target,
}

/// The learner's native language as a prompt name, when it's known and
/// differs from the target language.
fn native_name(profile: &Profile, target: &LanguagePack) -> Option<&'static str> {
    language::display_name(&profile.native_lang).filter(|name| *name != target.name)
}

/// The prompt name of the language explanations are written in.
pub fn explanation_language(
    mode: ExplanationLanguage,
    profile: &Profile,
    target: &LanguagePack,
) -> &'static str {
    let beginner = matches!(profile.cefr_level.as_str(), "A1" | "A2");
    let native = native_name(profile, target);
    let use_native = match mode {
        ExplanationLanguage::Auto => beginner,
        ExplanationLanguage::Native => true,
        ExplanationLanguage::Target => false,
    };
    match native {
        Some(name) if use_native => name,
        _ => target.prompt_name,
    }
}

fn target_pack(profile: &Profile) -> AppResult<LanguagePack> {
    language::require(&profile.target_lang)
}

/// " <notes>" appended to the "Always reply in …" rule, or "" when the
/// language has none (English), which keeps that prompt unchanged.
fn language_notes(target: &LanguagePack) -> String {
    if target.tutor_notes.is_empty() {
        String::new()
    } else {
        format!(" {}", target.tutor_notes)
    }
}

/// "Their native language is X." or "" when unknown or the same language.
fn native_language_line(profile: &Profile, target: &LanguagePack) -> String {
    native_name(profile, target)
        .map(|name| format!("Their native language is {name}."))
        .unwrap_or_default()
}

pub fn tutor_system_prompt(profile: &Profile) -> AppResult<String> {
    let target = target_pack(profile)?;
    let native_language_line = native_language_line(profile, &target);

    let prompt = TUTOR_SYSTEM_V1
        .replace("{{target_language}}", target.prompt_name)
        .replace("{{language_notes}}", &language_notes(&target))
        .replace("{{native_language_line}}", &native_language_line)
        .replace("{{cefr_level}}", &profile.cefr_level)
        .replace("{{level_guidance}}", level_guidance(&profile.cefr_level));

    // Collapse the gap left when an optional line is empty.
    Ok(prompt.replace(". \n", ".\n").trim().to_string())
}

/// System prompt for correction analysis. `learner_patterns` are the
/// learner's existing `error_patterns`, most relevant first; they are listed
/// before the language's starter keys so the model reuses them.
pub fn analysis_system_prompt(
    profile: &Profile,
    learner_patterns: &[KnownPattern],
    explain: ExplanationLanguage,
) -> AppResult<String> {
    let target = target_pack(profile)?;
    let explanation = explanation_language(explain, profile, &target);
    // In the native language, the target-language words still stay as they are.
    let explanation_language = if explanation == target.prompt_name {
        explanation.to_string()
    } else {
        format!(
            "{explanation}, quoting the {} words as they are",
            target.prompt_name
        )
    };

    let mut lines: Vec<String> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for p in learner_patterns.iter().take(MAX_LEARNER_PATTERNS) {
        if !seen.contains(&p.key.as_str()) {
            seen.push(&p.key);
            lines.push(format!("- {}: {}", p.key, p.description));
        }
    }
    for (key, description) in target.patterns() {
        if !seen.contains(&key) {
            seen.push(key);
            lines.push(format!("- {key}: {description}"));
        }
    }

    // How to write topics and lemmas. Lowercase, except in a language that
    // capitalizes its nouns, where "haus" would be a spelling mistake.
    let (topic_case, topic_case_note, lemma_case) = if target.capitalized_nouns {
        (
            "",
            ", with nouns capitalized",
            "with nouns capitalized and all other words lowercase",
        )
    } else {
        ("lowercase ", "", "lowercase")
    };

    let prompt = ANALYSIS_V1
        .replace("{{topic_case}}", topic_case)
        .replace("{{topic_case_note}}", topic_case_note)
        .replace("{{lemma_case}}", lemma_case)
        .replace("{{target_language}}", target.prompt_name)
        .replace(
            "{{native_language_line}}",
            &native_language_line(profile, &target),
        )
        .replace("{{cefr_level}}", &profile.cefr_level)
        .replace(
            "{{explanation_guidance}}",
            explanation_guidance(&profile.cefr_level),
        )
        .replace("{{explanation_language}}", &explanation_language)
        .replace("{{level_focus}}", level_focus(&profile.cefr_level))
        .replace("{{known_patterns}}", &lines.join("\n"))
        .replace("{{example}}", target.analysis_example);

    Ok(prompt.replace(". \n", ".\n").trim().to_string())
}

/// System prompt for the end-of-session summary.
pub fn session_summary_prompt(
    profile: &Profile,
    explain: ExplanationLanguage,
) -> AppResult<String> {
    let target = target_pack(profile)?;
    let explanation = explanation_language(explain, profile, &target);
    let language_rule = if explanation == target.prompt_name {
        format!(
            "Write in {}, with words and sentences that a learner at {} level understands.",
            target.prompt_name, profile.cefr_level
        )
    } else {
        format!(
            "Write in {explanation}, in simple, clear sentences. Quote the {} words as they are.",
            target.prompt_name
        )
    };
    let prompt = SESSION_SUMMARY_V1
        .replace("{{language_rule}}", &language_rule)
        .replace("{{target_language}}", target.prompt_name)
        .replace(
            "{{native_language_line}}",
            &native_language_line(profile, &target),
        )
        .replace("{{cefr_level}}", &profile.cefr_level);
    Ok(prompt.replace(". \n", ".\n").trim().to_string())
}

/// System prompt for translating a whole tutor message (M12).
pub fn translate_message_prompt(profile: &Profile) -> AppResult<String> {
    translation_prompt(TRANSLATE_MESSAGE_V1, profile)
}

/// System prompt for the meaning of one word, marked `[[like this]]` (M12).
pub fn translate_word_prompt(profile: &Profile) -> AppResult<String> {
    translation_prompt(TRANSLATE_WORD_V1, profile)
}

fn translation_prompt(template: &str, profile: &Profile) -> AppResult<String> {
    let target = target_pack(profile)?;
    let native = native_name(profile, &target).ok_or_else(|| {
        AppError::Invalid(
            "translations need a native language other than the one you practice".into(),
        )
    })?;
    Ok(template
        .replace("{{target_language}}", target.prompt_name)
        .replace("{{native_language}}", native)
        .trim()
        .to_string())
}

/// Things the tutor can open a conversation with. Everyday and concrete, so
/// they work at every level and in every language.
const OPENING_TOPICS: &[&str] = &[
    "food or something they cooked or ate recently",
    "plans for the coming weekend",
    "a film or series they watched",
    "music they have been listening to",
    "a place they would like to travel to",
    "their neighborhood or home town",
    "a hobby or something they like doing in their free time",
    "sports or ways of staying active",
    "an animal or pet",
    "their morning or evening routine",
    "the weather and the season where they are",
    "a book, game or app they enjoy",
    "work or studies",
    "a favorite holiday or celebration",
    "something they learned or tried recently",
    "friends or family",
    "a happy childhood memory",
    "something they are looking forward to",
];

/// A section appended to the tutor prompt so conversations don't all open the
/// same way. The topic is derived from the session id: it differs between
/// sessions but stays put within one, with nothing extra to store.
pub fn opening_section(session_id: &str) -> String {
    format!(
        "Opening the conversation:\n\
         - You already know this learner, so never say it is nice or a pleasure to meet them. Don't just ask how their day is going.\n\
         - If the learner only greets you, greet them back in a few words, then go straight to a question about this topic: {}.\n\
         - As soon as the learner brings up something of their own, follow them and forget this topic.",
        opening_topic(session_id)
    )
}

/// FNV-1a over the id. Tiny and stable across builds, unlike the standard
/// library's hasher, so a reopened conversation keeps its topic.
fn opening_topic(session_id: &str) -> &'static str {
    let hash = session_id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    OPENING_TOPICS[(hash % OPENING_TOPICS.len() as u64) as usize]
}

/// How to word a correction's explanation for the learner's level.
fn explanation_guidance(cefr: &str) -> &'static str {
    match cefr {
        "A1" | "A2" => {
            "One short sentence with very simple words. Avoid grammar terms; show the rule with the words themselves."
        }
        "B1" | "B2" => {
            "One or two short sentences. Common grammar terms (tense, article, plural) are fine."
        }
        "C1" | "C2" => {
            "One or two concise sentences. You may mention nuance, register or what a native speaker would expect."
        }
        _ => "One or two short, simple sentences.",
    }
}

/// What to prioritize (and skip) at each level, so beginners aren't buried
/// in style notes.
fn level_focus(cefr: &str) -> &'static str {
    match cefr {
        "A1" | "A2" => {
            "- At this level, focus on errors that matter: verb forms, basic word order and wrong words. Skip \"naturalness\" unless the phrase would confuse a listener."
        }
        "B1" | "B2" => {
            "- At this level, flag grammar and vocabulary errors, and naturalness only when a phrase clearly sounds wrong to a native speaker."
        }
        "C1" | "C2" => {
            "- At this level, also flag subtle issues: collocations, register and phrases a native speaker would not use."
        }
        _ => "",
    }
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
        profile_in("en", native, cefr)
    }

    fn profile_in(target: &str, native: &str, cefr: &str) -> Profile {
        Profile {
            id: "p".into(),
            display_name: "Learner".into(),
            native_lang: native.into(),
            target_lang: target.into(),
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
    fn translation_prompts_name_both_languages() {
        let p = profile_in("de", "pt", "B1");
        for prompt in [translate_message_prompt(&p), translate_word_prompt(&p)] {
            let prompt = prompt.unwrap();
            assert!(!prompt.contains("{{"), "unfilled placeholder in:\n{prompt}");
            assert!(prompt.contains("German") && prompt.contains("Portuguese"));
        }
    }

    #[test]
    fn translation_needs_another_native_language() {
        for (target, native) in [("en", "und"), ("en", "en"), ("pt-BR", "pt")] {
            let err = translate_message_prompt(&profile_in(target, native, "B1")).unwrap_err();
            assert_eq!(err.kind(), "invalid", "{native} -> {target}");
        }
    }

    #[test]
    fn opening_topic_is_stable_per_session_and_varies_between_them() {
        assert_eq!(opening_section("abc"), opening_section("abc"));
        let topics: std::collections::HashSet<_> = (0..200)
            .map(|_| opening_topic(&uuid::Uuid::now_v7().to_string()))
            .collect();
        assert!(topics.len() > OPENING_TOPICS.len() / 2, "{topics:?}");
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
    fn analysis_prompt_fills_placeholders_and_lists_keys() {
        let learner = [
            KnownPattern {
                key: "she_dont".into(),
                description: "don't with she/he".into(),
            },
            // Duplicate of a starter key: listed once, learner's wording wins.
            KnownPattern {
                key: "articles".into(),
                description: "a/the".into(),
            },
        ];
        let p = analysis_system_prompt(&profile("pt", "A2"), &learner, ExplanationLanguage::Target)
            .unwrap();
        assert!(!p.contains("{{"), "unfilled placeholder in:\n{p}");
        assert!(p.contains("expert English teacher"));
        assert!(p.contains("Their native language is Portuguese."));
        assert!(p.contains("Avoid grammar terms"));
        assert!(p.contains("Skip \"naturalness\""));
        let first = p.find("- she_dont:").unwrap();
        assert!(
            first < p.find("- third_person_s:").unwrap(),
            "learner keys first"
        );
        assert_eq!(p.matches("- articles:").count(), 1);
        assert!(p.contains("- articles: a/the"));
        assert!(p.contains("we swimmed"), "has the worked example");
    }

    /// `cargo test print_analysis_prompt -- --nocapture` to eyeball it.
    #[test]
    fn print_analysis_prompt() {
        println!(
            "{}",
            analysis_system_prompt(&profile("pt", "B1"), &[], ExplanationLanguage::Auto).unwrap()
        );
    }

    #[test]
    fn summary_prompt_fills_placeholders() {
        let p = session_summary_prompt(&profile("pt", "A2"), ExplanationLanguage::Target).unwrap();
        assert!(!p.contains("{{"), "unfilled placeholder in:\n{p}");
        assert!(p.contains("English practice conversation"));
        assert!(p.contains("a learner at A2 level"));
        assert!(p.contains("Their native language is Portuguese."));
        assert!(p.contains("Plain text only"));
    }

    /// English prompts must not change while M6 adds languages. If one
    /// changes on purpose, update the file under `src/tutor/snapshots/`.
    #[test]
    fn english_prompts_match_snapshots() {
        let p = profile("pt", "B1");
        assert_eq!(
            tutor_system_prompt(&p).unwrap(),
            include_str!("snapshots/tutor_en_b1.txt")
        );
        assert_eq!(
            session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
            include_str!("snapshots/summary_en_b1.txt")
        );
    }

    #[test]
    fn language_notes_follow_the_reply_rule() {
        let mut pack = language::ENGLISH;
        assert_eq!(language_notes(&pack), "");
        pack.tutor_notes = "Use British spelling.";
        let rule = TUTOR_SYSTEM_V1
            .lines()
            .find(|l| l.contains("{{language_notes}}"))
            .unwrap()
            .replace("{{target_language}}", pack.prompt_name)
            .replace("{{language_notes}}", &language_notes(&pack));
        assert_eq!(rule, "- Always reply in English. Use British spelling.");
    }

    #[test]
    fn analysis_prompt_lists_shared_keys_once() {
        let p =
            analysis_system_prompt(&profile("pt", "B1"), &[], ExplanationLanguage::Auto).unwrap();
        for (key, _) in language::SHARED_PATTERNS {
            assert_eq!(p.matches(&format!("- {key}:")).count(), 1, "{key}");
        }
        assert!(p.contains("- articles: Articles a / an / the"));
    }

    #[test]
    fn rejects_unsupported_target_language() {
        let mut p = profile("en", "B1");
        p.target_lang = "xx".into();
        assert_eq!(tutor_system_prompt(&p).unwrap_err().kind(), "invalid");
    }

    #[test]
    fn explanation_language_by_mode_level_and_native() {
        use ExplanationLanguage::{Auto, Native, Target};
        let es = language::SPANISH;
        let lang =
            |mode, native, cefr| explanation_language(mode, &profile_in("es", native, cefr), &es);
        for cefr in ["A1", "A2"] {
            assert_eq!(lang(Auto, "pt", cefr), "Portuguese", "{cefr}");
            assert_eq!(lang(Native, "pt", cefr), "Portuguese");
            assert_eq!(lang(Target, "pt", cefr), "Spanish");
        }
        for cefr in ["B1", "B2", "C1", "C2"] {
            assert_eq!(lang(Auto, "pt", cefr), "Spanish", "{cefr}");
            assert_eq!(lang(Native, "pt", cefr), "Portuguese");
            assert_eq!(lang(Target, "pt", cefr), "Spanish");
        }
        // Unknown native language: always the target language.
        for mode in [Auto, Native, Target] {
            for cefr in ["A1", "B2"] {
                assert_eq!(lang(mode, "und", cefr), "Spanish", "{mode:?} {cefr}");
            }
        }
        // A native speaker practicing their own language gets it either way.
        assert_eq!(lang(Native, "es", "A1"), "Spanish");
    }

    #[test]
    fn native_explanations_reach_both_prompts() {
        let p = profile_in("es", "pt", "A2");
        let a = analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap();
        assert!(
            a.contains("Write it in Portuguese, quoting the Spanish words as they are, addressed"),
            "{a}"
        );
        let s = session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap();
        assert!(
            s.contains("- Write in Portuguese, in simple, clear sentences."),
            "{s}"
        );
        assert!(!s.contains("{{"));

        let b1 = profile_in("es", "pt", "B1");
        let a = analysis_system_prompt(&b1, &[], ExplanationLanguage::Auto).unwrap();
        assert!(a.contains("Write it in Spanish, addressed"), "{a}");
    }

    /// Spanish prompts, checked word for word. After an intended change, run
    /// `YAPPA_UPDATE_SNAPSHOTS=1 cargo test spanish_prompts` and review the diff.
    #[test]
    fn spanish_prompts_match_snapshots() {
        let p = profile_in("es", "pt", "B1");
        if std::env::var_os("YAPPA_UPDATE_SNAPSHOTS").is_some() {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tutor/snapshots");
            for (file, text) in [
                ("tutor_es_b1.txt", tutor_system_prompt(&p).unwrap()),
                (
                    "analysis_es_b1.txt",
                    analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap(),
                ),
                (
                    "summary_es_b1.txt",
                    session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
                ),
            ] {
                std::fs::write(format!("{dir}/{file}"), text).unwrap();
            }
            return;
        }
        let tutor = tutor_system_prompt(&p).unwrap();
        assert!(tutor.contains("practice speaking Spanish"));
        assert!(tutor.contains("- Always reply in Spanish. Use neutral Latin American Spanish"));
        assert_eq!(tutor, include_str!("snapshots/tutor_es_b1.txt"));

        let analysis = analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap();
        assert!(analysis.contains("expert Spanish teacher"));
        assert!(analysis.contains("- ser_estar: Ser vs estar"));
        assert!(analysis.contains("muy frío"), "has the Spanish example");
        assert!(!analysis.contains("third_person_s"), "no English keys");
        assert_eq!(analysis, include_str!("snapshots/analysis_es_b1.txt"));

        assert_eq!(
            session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
            include_str!("snapshots/summary_es_b1.txt")
        );
    }

    /// Brazilian Portuguese prompts, checked word for word (regenerate with
    /// `YAPPA_UPDATE_SNAPSHOTS=1 cargo test portuguese_prompts`).
    #[test]
    fn portuguese_prompts_match_snapshots() {
        let p = profile_in("pt-BR", "en", "B1");
        if std::env::var_os("YAPPA_UPDATE_SNAPSHOTS").is_some() {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tutor/snapshots");
            for (file, text) in [
                ("tutor_pt_br_b1.txt", tutor_system_prompt(&p).unwrap()),
                (
                    "analysis_pt_br_b1.txt",
                    analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap(),
                ),
                (
                    "summary_pt_br_b1.txt",
                    session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
                ),
            ] {
                std::fs::write(format!("{dir}/{file}"), text).unwrap();
            }
            return;
        }
        let tutor = tutor_system_prompt(&p).unwrap();
        assert!(tutor.contains("practice speaking Brazilian Portuguese"));
        assert!(tutor.contains("Brazilian Portuguese. Use você with the learner"));
        assert_eq!(tutor, include_str!("snapshots/tutor_pt_br_b1.txt"));

        let analysis = analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap();
        assert!(analysis.contains("expert Brazilian Portuguese teacher"));
        assert!(analysis.contains("- preposition_contractions:"));
        assert!(analysis.contains("em o shopping"), "has the example");
        assert!(!analysis.contains("por_para"), "no Spanish keys");
        assert_eq!(analysis, include_str!("snapshots/analysis_pt_br_b1.txt"));

        assert_eq!(
            session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
            include_str!("snapshots/summary_pt_br_b1.txt")
        );
    }

    #[test]
    fn a_portuguese_speaker_learning_brazilian_portuguese_gets_it_either_way() {
        let p = profile_in("pt-BR", "pt", "A1");
        let lang = explanation_language(ExplanationLanguage::Native, &p, &language::PORTUGUESE_BR);
        assert_eq!(lang, "Brazilian Portuguese");
    }

    /// Italian prompts, checked word for word (regenerate with
    /// `YAPPA_UPDATE_SNAPSHOTS=1 cargo test italian_prompts`).
    #[test]
    fn italian_prompts_match_snapshots() {
        let p = profile_in("it", "en", "B1");
        if std::env::var_os("YAPPA_UPDATE_SNAPSHOTS").is_some() {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tutor/snapshots");
            for (file, text) in [
                ("tutor_it_b1.txt", tutor_system_prompt(&p).unwrap()),
                (
                    "analysis_it_b1.txt",
                    analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap(),
                ),
                (
                    "summary_it_b1.txt",
                    session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
                ),
            ] {
                std::fs::write(format!("{dir}/{file}"), text).unwrap();
            }
            return;
        }
        let tutor = tutor_system_prompt(&p).unwrap();
        assert!(tutor.contains("practice speaking Italian"));
        assert!(tutor.contains("tu with the learner"));
        assert_eq!(tutor, include_str!("snapshots/tutor_it_b1.txt"));

        let analysis = analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap();
        assert!(analysis.contains("expert Italian teacher"));
        assert!(analysis.contains("- auxiliary_essere_avere:"));
        assert!(analysis.contains("ho andato"), "has the example");
        assert_eq!(analysis, include_str!("snapshots/analysis_it_b1.txt"));

        assert_eq!(
            session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
            include_str!("snapshots/summary_it_b1.txt")
        );
    }

    /// German prompts, checked word for word (regenerate with
    /// `YAPPA_UPDATE_SNAPSHOTS=1 cargo test german_prompts`).
    #[test]
    fn german_prompts_match_snapshots() {
        let p = profile_in("de", "en", "B1");
        if std::env::var_os("YAPPA_UPDATE_SNAPSHOTS").is_some() {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tutor/snapshots");
            for (file, text) in [
                ("tutor_de_b1.txt", tutor_system_prompt(&p).unwrap()),
                (
                    "analysis_de_b1.txt",
                    analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap(),
                ),
                (
                    "summary_de_b1.txt",
                    session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
                ),
            ] {
                std::fs::write(format!("{dir}/{file}"), text).unwrap();
            }
            return;
        }
        let tutor = tutor_system_prompt(&p).unwrap();
        assert!(tutor.contains("practice speaking German"));
        assert!(tutor.contains("du with the learner"));
        assert_eq!(tutor, include_str!("snapshots/tutor_de_b1.txt"));

        let analysis = analysis_system_prompt(&p, &[], ExplanationLanguage::Auto).unwrap();
        assert!(analysis.contains("expert German teacher"));
        assert!(analysis.contains("- preposition_case:"));
        assert!(analysis.contains("same word, with nouns capitalized"));
        assert!(analysis.contains("mit meine Freunde"), "has the example");
        assert_eq!(analysis, include_str!("snapshots/analysis_de_b1.txt"));

        assert_eq!(
            session_summary_prompt(&p, ExplanationLanguage::Auto).unwrap(),
            include_str!("snapshots/summary_de_b1.txt")
        );
    }
}
