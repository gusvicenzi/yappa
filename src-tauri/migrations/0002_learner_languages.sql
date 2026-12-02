-- M6: per-language CEFR levels.
--
-- Native language stays on learner_profile (it belongs to the person). The
-- level belongs to the person *and* a language, and so does the list of
-- languages they study. learner_profile.target_lang now means "the active
-- language"; learner_profile.cefr_level is legacy and no longer read.

CREATE TABLE learner_languages (
    profile_id   TEXT NOT NULL REFERENCES learner_profile (id) ON DELETE CASCADE,
    target_lang  TEXT NOT NULL,
    cefr_level   TEXT NOT NULL CHECK (cefr_level IN ('A1', 'A2', 'B1', 'B2', 'C1', 'C2')),
    added_at     TEXT NOT NULL,
    last_used_at TEXT,
    PRIMARY KEY (profile_id, target_lang)
);

-- Existing installs: carry the current (English) level over.
INSERT INTO learner_languages (profile_id, target_lang, cefr_level, added_at, last_used_at)
SELECT id, target_lang, cefr_level, created_at, NULL FROM learner_profile;

-- The sidebar lists sessions per language.
CREATE INDEX idx_sessions_profile_lang_started ON sessions (profile_id, target_lang, started_at DESC);
