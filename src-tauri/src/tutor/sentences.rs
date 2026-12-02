//! Splits a streamed reply into sentences, so each one can be synthesized
//! and played while the model is still writing the rest.
//!
//! A sentence ends at `.`, `!`, `?` or `…` (plus any closing quotes or
//! brackets) followed by whitespace, or at a line break. To avoid cutting
//! "Mr. Smith" or "e.g. this", a `.` only counts once we've seen the next
//! word: it must not start with a lowercase letter, and the word before the
//! dot must not be a known abbreviation or a single-letter initial.

use crate::tutor::language::LanguagePack;

/// Split long sentences without punctuation at the last comma/space after
/// this many characters, so TTS never waits on a run-on sentence.
const MAX_CHARS: usize = 220;
/// When force-splitting, prefer a break point after at least this many chars.
const MIN_SPLIT_AT: usize = 60;

const CLOSERS: &[char] = &['"', '\'', ')', ']', '”', '’', '»'];

pub struct SentenceSplitter {
    buf: String,
    abbreviations: &'static [&'static str],
}

impl SentenceSplitter {
    pub fn new(lang: &LanguagePack) -> Self {
        Self {
            buf: String::new(),
            abbreviations: lang.abbreviations,
        }
    }

    /// Add streamed text; returns the sentences it completed (trimmed,
    /// non-empty), in order.
    pub fn push(&mut self, delta: &str) -> Vec<String> {
        self.buf.push_str(delta);
        let mut out = Vec::new();
        while let Some(end) = self.next_boundary() {
            let rest = self.buf.split_off(end);
            let sentence = std::mem::replace(&mut self.buf, rest);
            push_trimmed(&mut out, &sentence);
        }
        if self.buf.chars().count() > MAX_CHARS
            && let Some(cut) = force_split_point(&self.buf)
        {
            let rest = self.buf.split_off(cut);
            let head = std::mem::replace(&mut self.buf, rest);
            push_trimmed(&mut out, &head);
        }
        out
    }

    /// The stream ended: return whatever is left.
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buf);
        let rest = rest.trim();
        (!rest.is_empty()).then(|| rest.to_string())
    }

    /// Byte index just after the first confirmed sentence end, if any.
    fn next_boundary(&self) -> Option<usize> {
        let s = &self.buf;
        let chars: Vec<(usize, char)> = s.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            let (pos, c) = chars[i];
            if c == '\n' {
                if !s[..pos].trim().is_empty() {
                    return Some(pos + 1);
                }
                i += 1;
                continue;
            }
            if !matches!(c, '.' | '!' | '?' | '…') {
                i += 1;
                continue;
            }
            // Swallow repeated terminators and closing quotes: `?!`, `..."`.
            let mut j = i + 1;
            while j < chars.len()
                && (matches!(chars[j].1, '.' | '!' | '?' | '…') || CLOSERS.contains(&chars[j].1))
            {
                j += 1;
            }
            // Need whitespace after, then the next word, to decide.
            let mut k = j;
            while k < chars.len() && chars[k].1.is_whitespace() && chars[k].1 != '\n' {
                k += 1;
            }
            if k == j {
                // No whitespace yet (end of buffer, or "3.5", "e.g.x").
                if j >= chars.len() {
                    return None;
                }
                i = j;
                continue;
            }
            if k >= chars.len() {
                return None; // haven't seen the next word yet
            }
            let next = chars[k].1;
            let is_period = c == '.' && j == i + 1;
            if is_period && (next.is_lowercase() || self.is_abbreviation(&s[..pos])) {
                i = k;
                continue;
            }
            if c == '.' && next.is_lowercase() {
                // Ellipsis mid-sentence: "Well... maybe".
                i = k;
                continue;
            }
            let end = chars.get(j).map(|&(p, _)| p).unwrap_or(s.len());
            return Some(end);
        }
        None
    }

    /// Is the word right before a `.` an abbreviation or initial?
    fn is_abbreviation(&self, before_dot: &str) -> bool {
        let word = before_dot
            .rsplit(|c: char| c.is_whitespace() || c == '(' || c == '"')
            .next()
            .unwrap_or("");
        if word.chars().count() == 1 && word.chars().all(char::is_uppercase) {
            return true; // initial: "J. K. Rowling"
        }
        let lower = word.to_lowercase();
        self.abbreviations.iter().any(|a| *a == lower)
    }
}

fn push_trimmed(out: &mut Vec<String>, s: &str) {
    let t = s.trim();
    if !t.is_empty() {
        out.push(t.to_string());
    }
}

/// Byte index to cut a run-on sentence: after the last `,;:` (or else the
/// last space) beyond `MIN_SPLIT_AT` characters.
fn force_split_point(s: &str) -> Option<usize> {
    let min_byte = s.char_indices().nth(MIN_SPLIT_AT).map(|(i, _)| i)?;
    let tail = &s[min_byte..];
    tail.rfind([',', ';', ':'])
        .map(|i| min_byte + i + 1)
        .or_else(|| tail.rfind(' ').map(|i| min_byte + i + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tutor::language::{ENGLISH, ITALIAN, PORTUGUESE_BR, SPANISH};

    /// Feed `text` in `chunk`-char pieces and collect all sentences.
    fn split(text: &str, chunk: usize) -> Vec<String> {
        split_in(&ENGLISH, text, chunk)
    }

    fn split_in(lang: &LanguagePack, text: &str, chunk: usize) -> Vec<String> {
        let mut sp = SentenceSplitter::new(lang);
        let chars: Vec<char> = text.chars().collect();
        let mut out = Vec::new();
        for piece in chars.chunks(chunk) {
            out.extend(sp.push(&piece.iter().collect::<String>()));
        }
        out.extend(sp.finish());
        out
    }

    fn all_chunkings(text: &str) -> Vec<Vec<String>> {
        [1, 2, 3, 5, 8, 1000]
            .iter()
            .map(|&n| split(text, n))
            .collect()
    }

    fn assert_split(text: &str, expected: &[&str]) {
        for (i, got) in all_chunkings(text).into_iter().enumerate() {
            assert_eq!(got, expected, "chunking #{i} of {text:?}");
        }
    }

    #[test]
    fn basic_sentences() {
        assert_split(
            "That sounds fun! Did you go alone? I love parks.",
            &["That sounds fun!", "Did you go alone?", "I love parks."],
        );
    }

    #[test]
    fn emits_a_sentence_as_soon_as_the_next_word_starts() {
        let mut sp = SentenceSplitter::new(&ENGLISH);
        assert!(
            sp.push("Nice to meet you.").is_empty(),
            "might be 'you. and'"
        );
        assert!(sp.push(" ").is_empty());
        assert_eq!(sp.push("W"), ["Nice to meet you."]);
        assert_eq!(sp.finish().as_deref(), Some("W"));
    }

    #[test]
    fn abbreviations_initials_and_decimals() {
        assert_split(
            "I met Mr. Smith and Dr. Jones at 3.5 km. J. K. Rowling was there too!",
            &[
                "I met Mr. Smith and Dr. Jones at 3.5 km.",
                "J. K. Rowling was there too!",
            ],
        );
        assert_split(
            "Try fruits, e.g. apples. They are great.",
            &["Try fruits, e.g. apples.", "They are great."],
        );
    }

    #[test]
    fn common_words_are_not_abbreviations() {
        assert_split(
            "I said no. Then we left. It was fine.",
            &["I said no.", "Then we left.", "It was fine."],
        );
    }

    #[test]
    fn ellipses_quotes_and_mixed_punctuation() {
        assert_split(
            "Well... maybe. He said \"Wow!\" Then he left?! Really…",
            &[
                "Well... maybe.",
                "He said \"Wow!\"",
                "Then he left?!",
                "Really…",
            ],
        );
    }

    #[test]
    fn line_breaks_end_sentences() {
        assert_split("First line\nSecond line", &["First line", "Second line"]);
        assert_split("\n\nHello.\n", &["Hello."]);
    }

    #[test]
    fn force_splits_run_on_text() {
        let long = "word ".repeat(30)
            + "and then, without any punctuation at all, it keeps going on and on and on and on and on and on and on forever";
        let parts = split(&long, 4);
        assert!(parts.len() >= 2, "{parts:?}");
        assert!(parts.iter().all(|p| p.chars().count() <= MAX_CHARS + 10));
        assert_eq!(parts.join(" "), long.trim());
    }

    fn assert_split_es(text: &str, expected: &[&str]) {
        for n in [1, 2, 3, 5, 8, 1000] {
            assert_eq!(
                split_in(&SPANISH, text, n),
                expected,
                "chunk {n} of {text:?}"
            );
        }
    }

    #[test]
    fn spanish_inverted_marks_start_a_new_sentence() {
        assert_split_es(
            "¡Qué bien! ¿Fuiste con tu familia? Me encanta la playa.",
            &[
                "¡Qué bien!",
                "¿Fuiste con tu familia?",
                "Me encanta la playa.",
            ],
        );
        assert_split_es(
            "Claro. ¿Y tú? ¡Cuéntame más!",
            &["Claro.", "¿Y tú?", "¡Cuéntame más!"],
        );
    }

    #[test]
    fn spanish_abbreviations_and_decimal_commas() {
        assert_split_es(
            "Hablé con la Sra. López y el Dr. Pérez. Ud. tiene razón, cuesta 3,5 euros. ¿Te parece caro?",
            &[
                "Hablé con la Sra. López y el Dr. Pérez.",
                "Ud. tiene razón, cuesta 3,5 euros.",
                "¿Te parece caro?",
            ],
        );
        assert_split_es(
            "Hay frutas, p.ej. mangos. Son ricas.",
            &["Hay frutas, p.ej. mangos.", "Son ricas."],
        );
    }

    fn assert_split_pt(text: &str, expected: &[&str]) {
        for n in [1, 2, 3, 5, 8, 1000] {
            assert_eq!(
                split_in(&PORTUGUESE_BR, text, n),
                expected,
                "chunk {n} of {text:?}"
            );
        }
    }

    #[test]
    fn portuguese_abbreviations_and_decimal_commas() {
        assert_split_pt(
            "Falei com o Sr. Silva e a Profa. Ana. Custa 2,5 reais, né? Que legal!",
            &[
                "Falei com o Sr. Silva e a Profa. Ana.",
                "Custa 2,5 reais, né?",
                "Que legal!",
            ],
        );
        assert_split_pt(
            "Gosto de frutas, p.ex. manga. Obs. é bem doce. E você?",
            &[
                "Gosto de frutas, p.ex. manga.",
                "Obs. é bem doce.",
                "E você?",
            ],
        );
    }

    fn assert_split_it(text: &str, expected: &[&str]) {
        for n in [1, 2, 3, 5, 8, 1000] {
            assert_eq!(
                split_in(&ITALIAN, text, n),
                expected,
                "chunk {n} of {text:?}"
            );
        }
    }

    #[test]
    fn italian_elisions_and_abbreviations() {
        assert_split_it(
            "Ho visto l'amico. Poi siamo andati all'università. Un po' tardi, no?",
            &[
                "Ho visto l'amico.",
                "Poi siamo andati all'università.",
                "Un po' tardi, no?",
            ],
        );
        assert_split_it(
            "Ho parlato con il Sig. Rossi e il Dott. Bianchi. Costa 2,50 euro, p.es. un caffè. Va bene?",
            &[
                "Ho parlato con il Sig. Rossi e il Dott. Bianchi.",
                "Costa 2,50 euro, p.es. un caffè.",
                "Va bene?",
            ],
        );
    }

    #[test]
    fn empty_and_whitespace() {
        assert_split("", &[]);
        assert_split("   \n  ", &[]);
    }
}
