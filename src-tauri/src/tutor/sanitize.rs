//! Safety net for tutor replies: the prompt asks for plain text, but small
//! models sometimes add markdown or emojis anyway. Everything saved (and,
//! from M3, spoken) goes through `plain_text` first.
//!
//! Rust note: `LazyLock` builds each regex once, on first use, and then
//! shares it, like a module-level `const re = /.../` in JS.

use std::sync::LazyLock;

use regex::Regex;

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]*\)").unwrap());
static LINE_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(?:#{1,6}\s+|>\s*|[-*+•]\s+|\d+[.)]\s+)").unwrap());
static EMPHASIS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\*{1,3}|_{2,3}|~~|`+)([^*_~`\n]+?)(\*{1,3}|_{2,3}|~~|`+)").unwrap()
});
static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static SPACE_BEFORE_PUNCT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+([,.!?;:])").unwrap());

/// Convert a model reply into a single line of plain, speakable text.
pub fn plain_text(reply: &str) -> String {
    let s = LINK.replace_all(reply, "$1");
    let s = LINE_MARKER.replace_all(&s, "");
    let s = EMPHASIS.replace_all(&s, "$2");
    let s: String = s
        .chars()
        .filter(|c| !is_emoji(*c))
        // Leftover lone markers, e.g. an unmatched `**`.
        .filter(|c| !matches!(c, '*' | '`' | '#'))
        .collect();
    let s = WHITESPACE.replace_all(&s, " ");
    let s = SPACE_BEFORE_PUNCT.replace_all(&s, "$1");
    s.trim().to_string()
}

/// Emoji and pictograph code points (plus the joiners/selectors that glue
/// them together). Good enough for TTS; not a full Unicode emoji parser.
fn is_emoji(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF   // pictographs, emoticons, transport, symbols
        | 0x2600..=0x27BF   // misc symbols and dingbats
        | 0x2B00..=0x2BFF   // arrows, stars
        | 0xFE00..=0xFE0F   // variation selectors
        | 0x200D            // zero-width joiner
        | 0x20E3            // keycap
        | 0xE0020..=0xE007F // tag characters (flags)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_plain_text_alone() {
        let s = "That's great! Did you enjoy it? I'd love to hear more.";
        assert_eq!(plain_text(s), s);
    }

    #[test]
    fn strips_emphasis_and_code() {
        assert_eq!(
            plain_text("That's **really** cool, and *so* `fun`!"),
            "That's really cool, and so fun!"
        );
    }

    #[test]
    fn strips_headings_lists_and_quotes() {
        let s = "## Nice\n- I like parks.\n* Me too.\n1. What about you?\n> quoted";
        assert_eq!(
            plain_text(s),
            "Nice I like parks. Me too. What about you? quoted"
        );
    }

    #[test]
    fn keeps_link_text_and_drops_url() {
        assert_eq!(
            plain_text("Check [this park](https://example.com) out."),
            "Check this park out."
        );
    }

    #[test]
    fn removes_emojis_and_tidies_spaces() {
        assert_eq!(
            plain_text("Wow 😄 that's amazing 👍🏽 !"),
            "Wow that's amazing!"
        );
    }

    #[test]
    fn keeps_snake_case_and_drops_lone_asterisks() {
        // Single underscores are not emphasis. A lone `*` is dropped: the
        // prompt asks the model to say symbols as words anyway.
        assert_eq!(plain_text("my_file is 2 * 3"), "my_file is 2 3");
    }
}
