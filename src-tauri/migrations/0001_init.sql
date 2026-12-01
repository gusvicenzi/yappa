-- Yappa initial schema.
-- Conventions: TEXT UUIDv7 ids, ISO-8601 UTC TEXT timestamps, BCP-47 language codes.
-- Migrations are append-only: never edit this file after it ships; add 0002_*.sql instead.

CREATE TABLE learner_profile (
    id           TEXT PRIMARY KEY NOT NULL,
    display_name TEXT NOT NULL,
    native_lang  TEXT NOT NULL,
    target_lang  TEXT NOT NULL,
    cefr_level   TEXT NOT NULL CHECK (cefr_level IN ('A1', 'A2', 'B1', 'B2', 'C1', 'C2')),
    created_at   TEXT NOT NULL
);

CREATE TABLE settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE sessions (
    id           TEXT PRIMARY KEY NOT NULL,
    profile_id   TEXT NOT NULL REFERENCES learner_profile (id) ON DELETE CASCADE,
    target_lang  TEXT NOT NULL,
    scenario     TEXT,
    llm_provider TEXT NOT NULL,
    llm_model    TEXT NOT NULL,
    started_at   TEXT NOT NULL,
    ended_at     TEXT,
    summary      TEXT
);
CREATE INDEX idx_sessions_profile_started ON sessions (profile_id, started_at DESC);

CREATE TABLE messages (
    id                 TEXT PRIMARY KEY NOT NULL,
    session_id         TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    seq                INTEGER NOT NULL,
    role               TEXT NOT NULL CHECK (role IN ('user', 'tutor', 'system')),
    text               TEXT NOT NULL,
    audio_path         TEXT,
    stt_engine         TEXT,
    stt_avg_confidence REAL,
    latency_ms         INTEGER,
    analysis_status    TEXT NOT NULL DEFAULT 'none'
                       CHECK (analysis_status IN ('none', 'pending', 'done', 'failed')),
    created_at         TEXT NOT NULL,
    UNIQUE (session_id, seq)
);
CREATE INDEX idx_messages_analysis_pending ON messages (analysis_status)
    WHERE analysis_status = 'pending';

CREATE TABLE message_words (
    message_id TEXT NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    idx        INTEGER NOT NULL,
    word       TEXT NOT NULL,
    start_ms   INTEGER NOT NULL,
    end_ms     INTEGER NOT NULL,
    confidence REAL NOT NULL,
    PRIMARY KEY (message_id, idx)
);

CREATE TABLE topics (
    id          TEXT PRIMARY KEY NOT NULL,
    target_lang TEXT NOT NULL,
    name        TEXT NOT NULL,
    category    TEXT,
    UNIQUE (target_lang, name)
);

CREATE TABLE session_topics (
    session_id TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    topic_id   TEXT NOT NULL REFERENCES topics (id) ON DELETE CASCADE,
    relevance  REAL NOT NULL DEFAULT 1.0,
    PRIMARY KEY (session_id, topic_id)
);
CREATE INDEX idx_session_topics_topic ON session_topics (topic_id);

CREATE TABLE error_patterns (
    id          TEXT PRIMARY KEY NOT NULL,
    profile_id  TEXT NOT NULL REFERENCES learner_profile (id) ON DELETE CASCADE,
    target_lang TEXT NOT NULL,
    key         TEXT NOT NULL,
    description TEXT NOT NULL,
    occurrences INTEGER NOT NULL DEFAULT 0,
    first_seen  TEXT NOT NULL,
    last_seen   TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'active'
                CHECK (status IN ('active', 'improving', 'mastered')),
    UNIQUE (profile_id, target_lang, key)
);
CREATE INDEX idx_error_patterns_profile_status ON error_patterns (profile_id, status);

CREATE TABLE corrections (
    id          TEXT PRIMARY KEY NOT NULL,
    message_id  TEXT NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL
                CHECK (kind IN ('grammar', 'vocabulary', 'naturalness', 'pronunciation')),
    original    TEXT NOT NULL,
    suggestion  TEXT NOT NULL,
    explanation TEXT NOT NULL,
    severity    INTEGER NOT NULL CHECK (severity BETWEEN 1 AND 3),
    pattern_id  TEXT REFERENCES error_patterns (id) ON DELETE SET NULL,
    created_at  TEXT NOT NULL
);
CREATE INDEX idx_corrections_message ON corrections (message_id);
CREATE INDEX idx_corrections_pattern ON corrections (pattern_id);

CREATE TABLE vocabulary (
    id                    TEXT PRIMARY KEY NOT NULL,
    profile_id            TEXT NOT NULL REFERENCES learner_profile (id) ON DELETE CASCADE,
    target_lang           TEXT NOT NULL,
    lemma                 TEXT NOT NULL,
    first_seen_message_id TEXT REFERENCES messages (id) ON DELETE SET NULL,
    times_used            INTEGER NOT NULL DEFAULT 0,
    times_misused         INTEGER NOT NULL DEFAULT 0,
    ease                  REAL NOT NULL DEFAULT 2.5,
    interval_days         INTEGER NOT NULL DEFAULT 0,
    due_at                TEXT,
    UNIQUE (profile_id, target_lang, lemma)
);
CREATE INDEX idx_vocabulary_due ON vocabulary (profile_id, target_lang, due_at);

CREATE TABLE installed_models (
    id                  TEXT PRIMARY KEY NOT NULL,
    kind                TEXT NOT NULL CHECK (kind IN ('stt', 'tts', 'vad', 'llm')),
    name                TEXT NOT NULL,
    file_path           TEXT NOT NULL,
    size_bytes          INTEGER NOT NULL,
    sha256              TEXT NOT NULL,
    license_id          TEXT NOT NULL,
    license_accepted_at TEXT NOT NULL,
    installed_at        TEXT NOT NULL
);
