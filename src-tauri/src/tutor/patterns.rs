//! When a recurring mistake (`error_patterns` row) counts as `improving` or
//! `mastered` (M4.5).
//!
//! The rule only looks at "clean turns": analyzed learner messages since the
//! pattern last occurred that were long enough (`min_words`) to have given
//! the learner a real chance to make the mistake again. A new occurrence
//! resets the pattern to `active` (see `db::analysis::save`).

use serde::{Deserialize, Serialize};

/// Stored in `error_patterns.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum PatternStatus {
    Active,
    Improving,
    Mastered,
}

/// Thresholds, stored in settings (`patterns` section).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PatternRule {
    /// Clean turns without the mistake before it is `improving`.
    pub improving_after: u32,
    /// Clean turns without the mistake before it is `mastered`.
    pub mastered_after: u32,
    /// A learner message needs at least this many words to count.
    pub min_words: u32,
}

impl Default for PatternRule {
    fn default() -> Self {
        Self {
            improving_after: 8,
            mastered_after: 25,
            min_words: 4,
        }
    }
}

impl PatternRule {
    pub fn status_for(&self, clean_turns: u32) -> PatternStatus {
        // A misconfigured rule (mastered before improving) still behaves:
        // `mastered` can never come earlier than `improving`.
        let mastered_after = self.mastered_after.max(self.improving_after);
        if clean_turns >= mastered_after {
            PatternStatus::Mastered
        } else if clean_turns >= self.improving_after {
            PatternStatus::Improving
        } else {
            PatternStatus::Active
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PatternStatus::*;

    #[test]
    fn default_thresholds() {
        let r = PatternRule::default();
        assert_eq!(r.status_for(0), Active);
        assert_eq!(r.status_for(7), Active);
        assert_eq!(r.status_for(8), Improving);
        assert_eq!(r.status_for(24), Improving);
        assert_eq!(r.status_for(25), Mastered);
        assert_eq!(r.status_for(1000), Mastered);
    }

    #[test]
    fn custom_and_misconfigured_rules() {
        let r = PatternRule {
            improving_after: 2,
            mastered_after: 3,
            min_words: 1,
        };
        assert_eq!(
            [0, 1, 2, 3].map(|n| r.status_for(n)),
            [Active, Active, Improving, Mastered]
        );

        let backwards = PatternRule {
            improving_after: 10,
            mastered_after: 5,
            min_words: 1,
        };
        assert_eq!(backwards.status_for(5), Active);
        assert_eq!(backwards.status_for(10), Mastered);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let r: PatternRule = serde_json::from_str(r#"{"improvingAfter":3}"#).unwrap();
        assert_eq!(r.improving_after, 3);
        assert_eq!(r.mastered_after, PatternRule::default().mastered_after);
    }
}
