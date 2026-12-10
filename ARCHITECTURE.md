# Yappa — Architecture

Yappa is a desktop app for practicing spoken conversation with an AI tutor. It is a Tauri 2 shell with two halves: a thin React UI, and a Rust core that does all the heavy work (audio, STT, LLM, TTS, persistence). By default everything runs locally.

```
┌──────────────────────── React (Vite + TS + Tailwind) ────────────────────────┐
│  ChatView · CorrectionsPanel · ProgressPage · Settings · ModelManager        │
│        │ invoke() commands            ▲ Channel<T> streams / emit() events   │
└────────┼──────────────────────────────┼──────────────────────────────────────┘
         ▼                              │
┌──────────────────────────────── Rust core (src-tauri) ───────────────────────┐
│ commands/  ── thin #[tauri::command] wrappers, map errors to strings         │
│     │                                                                        │
│ tutor/     ── TurnOrchestrator: STT → LLM stream → sentence split → TTS      │
│     │         prompts, CEFR adaptation, analysis (corrections) pipeline      │
│     ├── llm/   trait LlmProvider   → OllamaProvider                          │
│     ├── stt/   trait SttEngine     → WhisperStt (whisper-rs, Metal on macOS) │
│     ├── tts/   trait TtsEngine     → OllamaTts (/v1/audio/speech, Phonon)    │
│     ├── audio/ capture (cpal thread + resample to 16 kHz) · playback (rodio) │
│     ├── models/ download manager (HTTP, sha256, license gate)                │
│     └── db/    sqlx SqlitePool, migrations, repositories                     │
│ settings.rs  typed Settings struct, persisted in `settings` table            │
│ state.rs     AppState held in Tauri managed state                            │
│ error.rs     AppError (thiserror) → serialized to the UI                     │
└──────────────────────────────────────────────────────────────────────────────┘
```

## Rust module layout

```
src-tauri/
  Cargo.toml
  tauri.conf.json
  Info.plist                 # NSMicrophoneUsageDescription (merged by Tauri)
  locales/<lang>.lproj/InfoPlist.strings  # permission prompts per language (M15)
  capabilities/default.json  # Tauri 2 permission set for the main window
  migrations/0001_init.sql   # embedded with sqlx::migrate!()
  prompts/tutor_system_v1.md # included at compile time with include_str!
  src/
    main.rs / lib.rs         # builder, plugin setup, command registration
    state.rs  settings.rs  error.rs  hardware.rs (M5.4 presets)
    locale.rs (interface language, M15)  menu.rs (macOS menu)
    commands/  mod.rs chat.rs voice.rs settings.rs models.rs progress.rs
    llm/       mod.rs (trait + types) ollama.rs stub.rs
    stt/       mod.rs whisper.rs stub.rs
    tts/       mod.rs ollama.rs stub.rs
    audio/     mod.rs capture.rs devices.rs playback.rs resample.rs stretch.rs
               voice_io.rs (macOS echo-cancelled mic + speaker, M7) echo.rs (test harness)
    tutor/     mod.rs orchestrator.rs prompt.rs sentences.rs analysis.rs language.rs replay.rs translate.rs
    vad/       mod.rs (SpeechModel trait, VadMachine, Detector) silero.rs stub.rs
    models/    mod.rs registry.rs download.rs
    db/        mod.rs profiles.rs sessions.rs messages.rs analysis.rs progress.rs
```

**Rust notes for a TS developer**
- `mod.rs` is like `index.ts`: it declares the module and re-exports its public items.
- The `commands/` functions stay thin, like Express route handlers. Logic lives in `tutor/` and the engine modules, so it can be unit-tested without Tauri.
- Errors use `thiserror` for one `AppError` enum. The `?` operator is like `await`-and-rethrow. Tauri commands must return a `Result<T, E>` where `E: Serialize`, so `AppError` serializes to `{ kind, message }`, plus `code` and `params` for a `UserError` (M15).

## Engine traits

The engines are chosen at runtime from settings, so they are stored as trait objects (`Arc<dyn LlmProvider>`). Native `async fn` in traits does not yet work with `dyn` (it isn't "object safe"), so we use the `async-trait` crate, which boxes the futures for us. Streams are returned as `BoxStream` from the `futures` crate. It's the Rust equivalent of returning an `AsyncIterable<T>`.

```rust
#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn id(&self) -> &'static str;                        // "ollama"
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn chat_stream(&self, req: ChatRequest)
        -> Result<BoxStream<'static, Result<ChatDelta>>>; // token deltas
    async fn chat_json(&self, req: ChatRequest, schema: serde_json::Value)
        -> Result<serde_json::Value>;                     // structured output (M4)
}

#[async_trait]
pub trait SttEngine: Send + Sync {
    fn id(&self) -> &'static str;
    // `lang` = pack.whisper_lang; `model` = catalog id from stt::resolve_model
    async fn transcribe(&self, pcm_16k_mono: Vec<f32>, lang: &str, model: &str) -> Result<Transcript>;
}
pub struct Transcript { text: String, words: Vec<Word>, avg_confidence: f32 }
pub struct Word { text: String, start_ms: u32, end_ms: u32, confidence: f32 }

#[async_trait]
pub trait TtsEngine: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;                       // "Phonon (Ollama)", for Settings
    fn capabilities(&self) -> TtsCapabilities;            // { speed: bool }
    fn languages(&self) -> &'static [&'static str];       // ["en"]; ["*"] for the stub
    async fn voices(&self, lang: &str) -> Result<Vec<Voice>>; // per language; may hit the network
    async fn synthesize(&self, text: &str, opts: &TtsOptions) -> Result<AudioClip>; // opts: lang, voice, speed
    fn speaks(&self, lang: &str) -> bool { /* default: languages() has lang or "*" */ }
}
pub struct AudioClip { samples: Vec<f32>, sample_rate: u32 } // mono
```

- **Capability-gated options.** Ollama's Phonon only accepts `speed = 1`. `OllamaTts::capabilities()` reports `speed: false`, so the UI hides the speed slider for it. Engines added later (Kokoro, Piper) can set `speed: true`. We do no DSP time-stretching.
- Each module has a `Stub*` implementation (it returns canned text, a silent clip, or a fixed transcript). M0 wires these in, and tests use them.
- `EngineRegistry` (in `state.rs`) builds the active `Arc<dyn …>` for each kind from `Settings`, and rebuilds it when settings change.

## Languages (M6)

Target languages: English (`en`), Spanish (`es`), Brazilian Portuguese (`pt-BR`), Italian (`it`) and German (`de`). Everything language-specific lives in a `LanguagePack` (`tutor/language.rs`). Logic never names a language.

**Codes.** `target_lang` is the pack code, a BCP-47 tag: a bare language where we teach one variety (`en`, `es`, `it`, `de`), or language plus region where varieties differ enough to need separate progress (`pt-BR`; a later `pt-PT` would be its own pack and its own sidebar section). Whisper takes only the primary subtag, so the pack carries `whisper_lang` ("pt"). Existing rows are all `en`, so no data changes.

**`LanguagePack` fields.** It is a `Copy` struct of `&'static` data compiled into the binary, the Rust version of a frozen TS object literal.

| Field | Example (pt-BR) | Shared or per language |
|---|---|---|
| `code`, `whisper_lang` | `pt-BR`, `pt` | per language |
| `name` / `prompt_name` / `native_name` | Portuguese / Brazilian Portuguese / Português | per language |
| `flag` | `br` (SVG asset key) | per language |
| `abbreviations` (splitter) | `sr sra dr dra prof etc pág av p.ex` | per language; the splitter logic is shared |
| `ordinal_dot`, `capitalized_nouns` | `false`, `false` | true only for German |
| `voice_sample` | "Oi! Eu sou sua professora de português…" | per language |
| `tutor_notes` | "Use você with the learner; a gente is fine…" | per language, empty for English |
| `common_patterns` | `SHARED_PATTERNS` + `ser_estar`, `preposition_contractions`, … | shared core plus per language |
| `analysis_example` | one worked JSON example | per language; it must use its own keys (tested) |
| `preferred_tts`, `system_voice_locales` | `system`, `["pt-BR"]` | per language |

`SHARED_PATTERNS` holds the keys that mean the same thing in every language: `verb_tense`, `verb_conjugation`, `articles`, `prepositions`, `number_agreement`, `pronouns`, `word_order`, `word_choice`, `collocation`. The UI treats them alike, and their descriptions are generic. A pack can override a shared key's description with its own wording (English keeps "Articles a / an / the"); the key stays shared. `gender_agreement` is not shared because English has no grammatical gender, so es/pt/it/de each list it themselves. Language-specific keys add what only that language has: `ser_estar`, `por_para`, `personal_a` and `gustar_verbs` (es); `preposition_contractions` and `personal_infinitive` (pt); `articulated_prepositions`, `auxiliary_essere_avere` and `ci_ne_pronouns` (it); `third_person_s` and `phrasal_verbs` (en). Keys are English snake_case ids (`normalize_key` is ASCII-only on purpose), and descriptions are English because the UI is English. Rows are keyed by `(profile_id, target_lang, key)`, so `articles` in Spanish and Italian never mix.

The pack field is `own_patterns`. Rust can't concatenate two `const` slices, so `LanguagePack::patterns()` returns an iterator that chains `SHARED_PATTERNS` (with overrides applied) with the pack's other own keys, like `[...shared, ...own]` evaluated lazily. Since M6.3 the English analysis prompt lists the shared keys first and adds `verb_conjugation`, `number_agreement` and `phrasal_verbs`. The tutor and summary prompts are byte-identical (snapshots in `src-tauri/src/tutor/snapshots/`).

The UI gets the supported packs from `list_languages` → `LanguageInfo { code, name, nativeName, flag }`. Code that reads a stored `target_lang` uses `language::require`, which turns an unknown code into an `invalid` error instead of falling back to English.

**Prompts.** There is one template per prompt with per-language fragments, not a prompt file per language. The rules (plain text, 1–3 sentences, end with a question, no corrections) are the same for every language and are the part most worth keeping in one place. Small local models follow English instructions at least as well as translated ones; in our test both local models answered in the target language without being told twice. Languages differ only in a few things:
- `{{target_language}}` uses `prompt_name`, so it says "Brazilian Portuguese", not "Portuguese".
- A new `{{language_notes}}` placeholder (`tutor_notes`) sets the variety and register. It sits at the end of the "Always reply in {{target_language}}." rule and is filled with " <notes>", or nothing for English, so the English prompt stays byte-identical, which a snapshot test checks.
- The explanation language (analysis explanations and the session summary) comes from the `analysis.explanationLanguage` setting, which the learner can change in Settings:
  - `auto` (the default): the native language at A1–A2 when it is known, otherwise the target language.
  - `native`: always the native language, falling back to the target language when the native language is unknown.
  - `target`: always the target language.
  Implemented in M6.8 (`prompt::explanation_language`). The analysis prompt's `{{explanation_language}}` placeholder replaces the hard-coded "Write it in {{target_language}}"; in the native language it reads "Write it in Portuguese, quoting the Spanish words as they are". The summary prompt's language rule became `{{language_rule}}`: in the target language it is the old sentence word for word (so the English snapshot is unchanged), and in the native language it asks for simple, clear sentences. The B1–B2 explanation guidance names language-neutral grammar terms ("tense, article, plural"). Settings → "Explain corrections in" picks the mode; with no native language set, explanations stay in the target language.
- Spanish (M6.8) teaches neutral Latin American Spanish (`tutor_notes`: tú with the learner, ustedes, never vosotros), so its system voices list Latin American locales first and Spain last. Its tutor, analysis and summary prompts are snapshot-tested (`*_es_b1.txt`; regenerate with `YAPPA_UPDATE_SNAPSHOTS=1 cargo test spanish_prompts`).
- Spanish quality (M6.9): `YAPPA_TEST_MODEL=<model> cargo test live_es -- --ignored --nocapture` runs six learner sentences with known mistakes and three correct ones through the real analysis prompt. Each mistake lists the pattern keys that count as a hit (e.g. "gracias para" may be `por_para` or `prepositions`). On 2026-12-02 both `ornith:9b` and `gemma4:12b-mlx` passed with no false positives. Two findings changed the pack. First, the models filed gender errors ("la casa… pequeño") under `number_agreement` until the worked example showed a `gender_agreement` correction ("el agua… frío" → "fría"). Second, both models accept "mi oficina es en el centro" (ser for a location), even with a location hint in the `ser_estar` description; the test uses an unambiguous case (estar with a profession) and notes this gap. ornith sometimes returns two overlapping corrections for one slip ("Yo gusto" and "gusto").
- Brazilian Portuguese (M6.10) ships as `pt-BR` only: Brazilian system voices only (`["pt-BR"]`; a European voice would model the wrong accent), `você` and `a gente` in the tutor notes, and its own keys `preposition_contractions`, `personal_infinitive` and `verb_prepositions`. A learner whose native language is Portuguese never gets "explanations in Portuguese" for it: native and target compare by `name`, so explanations stay in Brazilian Portuguese. Prompts are snapshot-tested (`*_pt_br_b1.txt`). `cargo test live_pt -- --ignored` passed on both models on 2026-12-02 (five mistake sentences, three correct, no false positives). Known gap: ornith:9b misses a dropped `de` when an adverb sits in between ("gosto muito cozinhar"); gemma4:12b catches it.
- Italian (M6.11): standard Italian with tu, `it-IT` voices, and its own keys `articulated_prepositions`, `auxiliary_essere_avere`, `passato_prossimo_imperfetto`, `past_participle_agreement` and `ci_ne_pronouns`. The splitter needs no change for elisions (`l'amico.`, `un po'`). Prompts are snapshot-tested (`*_it_b1.txt`). `cargo test live_it -- --ignored` on 2026-12-02: gemma4:12b-mlx passed (five mistake sentences, three correct, no false positives); ornith:9b missed "ho andato" (even though the worked example shows exactly that) and "lo pane", with no false positives. **Use gemma4:12b (or larger) for Italian.** The test stays strict, so it fails on ornith:9b on purpose.
- German (M11): standard German from Germany with du, `de-DE` voices, and its own keys `verb_second`, `subordinate_word_order`, `preposition_case`, `accusative_dative`, `adjective_endings`, `auxiliary_haben_sein`, `past_participle`, `separable_verbs`, `plural_forms` and `negation`. Two pack fields exist because of German. `ordinal_dot` keeps "am 3. Oktober" in one sentence (German capitalizes nouns, so the next word can't tell); the cost is that "Ich bin 25. Und du?" is spoken as one clip. `capitalized_nouns` asks the model for capitalized nouns in lemmas and topics and stops `validate` from lowercasing them, so Progress shows "Haus"; a model that returned both "haus" and "Haus" would count two words, but merging them would also merge "essen" and "Essen". The worked example shows verb-last order with "dass", not "weil", because main-clause order after "weil" is common in speech. Prompts are snapshot-tested (`*_de_b1.txt`). `cargo test live_de -- --ignored` on 2026-12-07: gemma4:12b-mlx passed (five mistake sentences, three correct, no false positives, nouns capitalized every time); ornith:9b missed "Morgen ich fahre" and "habe ich ins Kino gegangen" (the worked example shows both kinds), with no false positives. **Use gemma4:12b (or larger) for German.** The test stays strict, so it fails on ornith:9b on purpose. The default system voice (Anna) round-trips through Whisper large-v3-turbo-q5_0 word for word, with confidence 0.99 (`live_system_german_round_trip`). `phonon:de` (opt-in) also came back word for word, with confidence 0.95.
- Conversation variety (M9): `prompt::opening_section(session_id)` is appended after the tutor template. It bans stock openers and suggests one everyday topic, hashed from the session id, so it differs between sessions and stays the same within one without a DB column. It applies to every language, since the reply language comes from the template.
- If a language ever needs truly different instructions, it gets `tutor_system_v2_<code>.md` and a pack field that picks it. That isn't needed today.

**Speech recognition.** Whisper always gets `set_language(pack.whisper_lang)`. Auto-detect is never used, because accented learner speech is often detected as English. In our round trip even native-like TTS with an English accent came back as `en`. Model choice is per language: `stt::resolve_model(settings, pack, installed)` takes the language's own pick (`stt.modelByLang`), then the global `stt.whisperModel` if it handles the language, then the preset's `whisper_multilingual` if installed, then any installed multilingual model (largest first, so no download is needed), and finally the preset's model, which the learner is asked to download. A pick that can't handle the language or isn't in the catalog is skipped; no preset (wizard skipped) means Balanced. `start_recording` refuses with the model's name when the resolved model isn't downloaded, and `stop_recording` passes it to the engine. Settings → Languages shows the picked language's resolved model (`list_speech_models_by_lang`), an "Automatic"/per-model select and a download button; Settings → Models holds the global default model. `.en` models are offered only for `en`. For other languages the presets use `whisper-small` (Light) and `whisper-large-v3-turbo-q5_0` (Balanced and Quality). The base multilingual model is offered but not recommended for es/pt/it: the Whisper paper's FLEURS results show the small models making several times more errors than large in these languages. `WhisperStt` keeps one loaded context and swaps when the model changes, so a learner switching languages pays one load (a second or two), not double RAM. Settings saves keep the STT engine (`Engines::rebuild`) when its id is unchanged, so an unrelated change doesn't drop the loaded model.

**Speech synthesis (M6.6, `tts/router.rs`).** `Engines.tts` is a `TtsRouter`: the engines available on this machine (a `Vec<Arc<dyn TtsEngine>>`) plus `tts.engineByLang`. `engine_for(pack)` returns the engine for a language: the learner's pick (`tts.engineByLang[lang]`), else the pack's `preferred_tts`. If that engine isn't available or doesn't speak the language, it returns an `Invalid` error ("No voice for Spanish yet: … Replies are shown as text."). `begin_reply` sends that error as `tts://error` and the reply stays text-only. `router::options(tts_settings, pack, engine)` builds the `TtsOptions` from `tts.voiceByLang[lang]` and `tts.speed` (the speed only applies when the engine supports it). Live replies use the session's language, replays use their message's session, and previews use the language picked in Settings. `engines.tts = "stub"` sends every language to `StubTts` (offline dev and tests). The old single `tts.voice` (always an English Phonon voice) is moved to `voiceByLang.en` on load and never written again. Settings → Languages shows the picked language's tutor voice: an engine select (only when more than one engine speaks it), a voice select, a preview button, and the reason when there's no voice. The speed slider (one global `tts.speed`) shows when that language's engine supports speed. Engines declare `languages()`:
- `OllamaTts` (Phonon): `["en", "es", "pt-BR", "de"]`. English uses the configured `tts.ollamaModel` (`phonon`, 31M, Apache-2.0); other languages use their pack's `phonon_model` (`phonon:es`, `phonon:pt`, `phonon:de`, 40M, CC BY-NC 4.0). The non-English tags are never a default: Spanish, Portuguese and German still prefer the system voices, and the learner opts in under Settings → Languages after `ollama pull`. A missing tag's error gives the pull command and the license. Round trip on this Mac (`live_phonon_round_trip`, Whisper large-v3-turbo-q5_0): both came back word for word, with confidence 0.98 (es) and 0.97 (pt), on par with the system voices. Each tag has one voice (`default`). `phonon:pt` speaks with a European Portuguese accent, so the pack's `phonon_accent` puts "European Portuguese accent" next to the engine in Settings (`TtsEngine::accent_note`, `TtsEngineOption.accentNote`).
- `SystemTts` (macOS): the system voices' locales. It runs `/usr/bin/say` with `--data-format=LEI16@24000 -o <tmp.wav>` in `spawn_blocking`, then `hound` turns the file into an `AudioClip` at the same 24 kHz as Phonon. The text is passed as an argument after `--`, never through a shell. `say -r` sets words per minute, so `capabilities().speed` is true. Implemented in M6.7 (`tts/system.rs`, macOS only): `languages()` is every supported pack, and the voices for a language are the installed ones whose locale is in `pack.system_voice_locales`, ordered by that list (the pack's variety first), then Premium › Enhanced › standard › the Eddy/Flo/Grandma family, then name. macOS's novelty voices (Zarvox, Bells…) are never listed. `say` quietly uses the system voice for an unknown name, so the engine checks the learner's voice against the installed list and falls back to the language's best voice; with no voice for the language it fails with "No Spanish voice is installed. Add one in System Settings → …". Speed 1.0 keeps the voice's own rate; other speeds pass `-r 175 × speed`. The installed list is cached and re-read whenever Settings lists voices. On macOS the router has both Phonon and the system voices, so English can switch to a system voice in Settings.
- `GoogleTts` (M8.2, `tts/google.rs`, every platform): Google Cloud Text-to-Speech REST v1, `languages()` = every pack. It is always registered but never a default; it only runs for a language whose engine the learner set to "Google Cloud". The API key is read from the keychain (`secrets::GOOGLE_TTS`) on each request, so a key saved or removed in Settings applies at once; without one it fails with "Add a Google Cloud API key in Settings → Models". The key goes in the `X-Goog-Api-Key` header. `voices(lang)` calls `GET /v1/voices?languageCode=<whisper_lang>` once per language (cached) and keeps Chirp 3 HD › Neural2 › WaveNet › Standard voices whose locale is in `pack.system_voice_locales` (that list is really "locales that suit this language"), ordered by locale, family, then name, and shown as "Kore · Chirp 3 HD · es-US". With no voice picked, or one not offered for the language, it uses the first: a Chirp 3 HD voice in the pack's variety. `synthesize` asks for `LINEAR16` at 24 kHz (a WAV, decoded with `hound`), cuts input at 5,000 bytes, and maps `speed` to `speakingRate` (`capabilities().speed = true`). A bad key, a disabled API, a 403 and quota errors each get an actionable message. Only the reply text goes to Google. Settings → Models → "Google Cloud voices" (`CloudVoicesSettings.tsx`, M8.3) saves the key through `set_cloud_key` from a password field and then only shows "API key saved · Replace · Remove"; it explains what is sent and how to get a key. Settings → Languages lists "Google Cloud" as an engine for every language. Measured on this Mac (M8.4, `live_google_tts`, Whisper large-v3-turbo-q5_0): every language defaults to a Chirp 3 HD voice in its variety (Achernar in en-US, es-US, pt-BR, it-IT; 110 / 82 / 43 / 37 voices offered), each sentence comes back in 1.0–1.8 s (Phonon: ~0.3 s), and Whisper hears it word for word with confidence 0.94 (en), 0.95 (es), 0.97 (pt-BR) and 0.98 (it). Sentences are synthesized while the previous one plays, so the extra latency mostly shows before the first sentence of a reply.

Measured on this Mac: about 0.4 s per sentence, and Whisper large-v3-turbo transcribes the output with 0.96–0.99 confidence in the right language. Phonon reading Spanish, Portuguese and Italian scored 0.62–0.87, was detected as English, and garbled Italian. A spike can later move to in-process `AVSpeechSynthesizer` (`objc2-avf-audio`); forum reports say its buffer callback sometimes never fires.

On Windows there is no local voice for es/pt/it/de: the router returns a clear error, and replies are text-only. WinRT `SpeechSynthesizer` is the planned path.

**UI model.** Native language is global (`learner_profile.native_lang`). CEFR level is per language (`learner_languages`). The "active language" is `learner_profile.target_lang`: the section the learner last used, which Progress and Models follow. Sessions keep their own `target_lang` forever, so analysis, summaries and the splitter always use the session's language, even after the learner switches. The sidebar shows one collapsible section per learner language:

```
┌ Yappa ─────────── Settings ┐
│ ▾ [ES] Spanish        B1 + │  ← active section (highlighted); + = new chat in Spanish
│     Mi fin de semana  14:02│
│     En el restaurante Nov 28│
│ ▸ [GB] English        B2 + │  ← collapsed; click header = make active
│ ▸ [BR] Português      A2 + │
│ + Add a language           │
│ ─────────────────────────  │
│ Progress · Models          │
└────────────────────────────┘
```

`[ES]` stands for the flag SVG. Flags are vendored 4:3 SVGs from `flag-icons` (MIT, license kept next to them) in `src/components/flags/`, rendered by one `<Flag flag code>` component as `<img>` (Vite serves them as files, so the 80 KB Spanish coat of arms stays out of the JS bundle). A pack whose flag isn't vendored shows a code badge ("FR"). A section never toggled is open only while active; a toggle is remembered in `localStorage`. Clicking another section's name, opening one of its conversations or pressing its "+" makes it active. The add-language dialog (`list_languages` + `add_learner_language`, then `set_active_language`) shows the packs as a flag grid with a level picker. Progress has a flag tab strip that also switches the active language; Models marks speech models that can't handle the active language. Emoji flags don't render on Windows (they show "ES" letters). The language name is always shown next to the flag, because a flag stands for a country, not a language. Settings has three tabs: General (native language, explanation language, microphone, auto-speak, barge-in), Models (tutor LLM, default Whisper model, VAD) and Languages (a chip per learner language, opening on the active one; its level via `update_learner_language`, its tutor voice and its speech model). Nothing in General or Models depends on the active language.

## Language-agnostic design (summary)

- Every learner-facing row carries `target_lang`. Adding a language means adding a `LanguagePack`, its tests and a flag. A language never needs a schema change; M6 needed one only for per-language *levels* (migration 0002).

## How to add a language

A new target language is data plus tests; no schema or logic change.

1. **Pack** (`tutor/language.rs`): add a `LanguagePack` const and list it in `SUPPORTED`. Fill every field:
   - `code` (BCP-47; add a region only when the variety needs separate progress, like `pt-BR`), `whisper_lang` (the primary subtag), `name`, `prompt_name` (with the variety), `native_name`, `flag`.
   - `abbreviations`: lowercase, no trailing dot (titles, "etc", "p.ex"-style ones).
   - `ordinal_dot` (true if ordinals are written "3.") and `capitalized_nouns` (true if every noun has a capital). Both are false for most languages.
   - `voice_sample`, and `tutor_notes` (variety and register, one or two sentences ending with a dot).
   - `own_patterns`: the language's own mistake keys, plus overrides of shared keys where the generic wording is too vague (e.g. `articles` with the actual articles). Add `gender_agreement` if the language has gender.
   - `analysis_example`: one learner sentence with three or four mistakes, the JSON answer with explanations written in the language, and only keys from `patterns()`. Include each kind of mistake you most want the model to file correctly (M6.9: gender errors went under `number_agreement` until the example showed one).
   - `preferred_tts` (`system` unless Phonon speaks it under a permissive license) and `system_voice_locales` (the variety's locales first).
   - If the native-language list should name it, add it to `display_name` and to `nativeLanguageOptions` in `src/lib/languages.ts` (names come from `Intl.DisplayNames`).
   - Translate its starter mistakes (`patterns()`) in every `src/i18n/catalog/*.json`; `every_catalog_has_every_rust_text` fails until you do.
2. **Tests:** `pack_invariants` runs on its own. Add a pack test (its keys, notes, voices), splitter tests in `tutor/sentences.rs` (abbreviations, decimal commas, the language's own punctuation or elisions), and prompt snapshots in `tutor/prompt.rs` (create the three empty files, then `YAPPA_UPDATE_SNAPSHOTS=1 cargo test <name>_prompts` and read the result). Update the order in `lists_supported_languages_for_the_ui`.
3. **Quality:** add a `live_<code>_analysis` test in `tutor/analysis.rs` with `check_live_samples`: five sentences with one clear mistake each (avoid ones that are correct in some reading, like Spanish "es cansada") and three correct ones. Run it on the tutor models you recommend, tune the example or descriptions, and write the results and known gaps under "Languages" above.
4. **Flag:** copy `flags/4x3/<country>.svg` from flag-icons into `src/components/flags/` and add it to `FLAGS` in `Flag.tsx`.
5. **Voices:** check `say -v '?'` lists voices for the locales, and that a reply round-trips through Whisper in the right language. Note on the watch-list any new voice source and its license.
6. **Docs:** the README language table, this file's "Languages" section, and PLAN.md.

## Data flow: one voice turn (M3 end state)

```
UI: hold PTT ──invoke(start_recording)──► audio::capture (dedicated thread, cpal)
UI: release  ──invoke(stop_recording, channel)──►
  1. capture → Vec<f32> at device rate → resample to 16 kHz mono (rubato)
  2. SttEngine::transcribe (tokio spawn_blocking; whisper is CPU/GPU bound)
     → channel: Transcript{ text, words }        → DB: messages + message_words
  3. LlmProvider::chat_stream(system prompt + history + user text)
     → channel: TutorDelta(token) …
  4. sentences::Splitter turns the token stream into complete sentences
     → bounded mpsc → TTS worker: synthesize(sentence) in order
     → playback queue (rodio Sink appends clips; plays while the next is synthesized)
  5. on stream end → DB: tutor message (text, latency_ms) → channel: TurnDone
  6. (M4) the user message was saved as analysis_status=pending; after the turn the
     command nudges AnalysisWorker (one background loop, one message at a time):
     chat_json(analysis schema) → validate → DB in one tx: corrections /
     error_patterns / topics / vocabulary / status=done (or failed)
     → event: analysis://ready { messageId, sessionId, status }
     The worker also runs once at startup to finish messages left pending.
     Local Ollama serves one request at a time, so a stuck analysis would queue the
     next tutor reply until its 120 s read timeout. Three guards stop that: every
     request caps output with num_predict (tutor 400, summary 600, analysis 2048),
     each analysis attempt has a 90 s deadline (not retried), and a new turn calls
     AnalysisWorker::begin_turn(), which drops the in-flight batch (still pending, so
     it is redone after the turn).
UI: Stop button ──invoke(stop_playback)──► clears the Sink, cancels the TTS worker (CancellationToken)
```

**Analysis output (M4, `tutor/analysis.rs`).** `chat_json` sends a JSON Schema as Ollama's `format` (streamed, then joined and parsed). The schema has `corrections[]` (`kind` grammar|vocabulary|naturalness, `original`, `suggestion`, `explanation`, `severity` 1–3, `pattern_key`, `pattern_description`), `topics[]` (`name`, `category` enum), and `vocabulary[]` (`word` as said, `lemma`, `misused`). The LLM never emits `pronunciation`, because it only sees text. Validation has two tiers:
- Hard errors (shape or enum mismatch, empty fields, severity out of range, an unusable key) trigger **one retry**, with the error fed back to the model.
- Soft fixes are applied silently: trimming, cutting off JSON syntax leaked into a string (`what he said"}],`), length and count caps, snake_case keys, lowercase lemmas, and de-duplication. Corrections that change nothing or quote words the learner never said are dropped, and so are vocabulary items whose `word` isn't in the message.

**Misheard words.** A word Whisper recognized with confidence < 0.5 (`UNCERTAIN_BELOW`) may be a mishearing, not a learner mistake (for example, "range" heard as "rain"). Spoken messages are therefore analyzed as a `LearnerText` carrying per-word confidence, and these words are handled at two layers:
- The prompt shows them as `[word?]` and tells the model never to correct them.
- Validation drops any correction or vocabulary item whose quote only matches where an uncertain word sits, and any topic whose name uses a word that was only heard uncertainly.

Typed text has no confidence data, so it is unaffected.

**Analysis prompt (`prompts/analysis_v1.md`).**
- The prompt gets a list of known pattern keys: the learner's own `error_patterns` first, then the `LanguagePack::common_patterns` starter keys. This is how the model reuses keys, so that the same mistake groups together across sessions.
- It also gets a worked example from `LanguagePack::analysis_example`, CEFR-specific guidance on explanations and focus, and the tutor's previous message as context only.
- Temperature is 0.
- The prompt tells the model that the text comes from speech recognition, so punctuation, capitals and spelling are never flagged.

**Analysis persistence (`db/analysis.rs`).** `save(message_id, analysis)` writes one message's results in a single transaction and sets `analysis_status = done` in that same transaction. If the message is already `done`, it is a no-op, so re-runs never double-count. The counting rules:
- `error_patterns.occurrences` goes up by 1 per correction, and a new occurrence puts the pattern back to `active`. The description is set once, when the pattern is created: from the `LanguagePack` for starter keys, otherwise from the model.
- `session_topics.relevance` is the number of messages in the session that touched the topic.
- `vocabulary.times_used` goes up by 1 per message, and `times_misused` goes up when the word was misused.

**Pattern status (M4.5, `tutor/patterns.rs`).** A pattern's status is computed from its *clean turns*: analyzed learner messages after its `last_seen` that have at least `minWords` words. With the defaults, 8 clean turns makes it `improving` and 25 makes it `mastered`. A new occurrence resets it to `active`. The thresholds live in the `patterns` settings section (`PatternRule`), which has no UI yet. Statuses are recomputed inside `save`'s transaction. `first_seen`/`last_seen` use the message's own `created_at`, not the analysis time.

**Progress page (M4.7, `db/progress.rs`).** `get_progress_summary` returns totals, the top 10 patterns, the top 15 topics, the 40 newest words, and the last 30 days of sessions, all for the `target_lang` the UI passes (the active language). Sessions are returned as raw points, and the UI groups them by *local* day, because SQL only knows UTC.

**Translations (M12, `tutor/translate.rs`, `prompts/translate_message_v1.md` and `translate_word_v1.md`).** A tutor message, or one clicked word of it, is translated into the learner's native language by the session's own model: `chat_json` with a one-field schema, temperature 0, a 600- or 60-token cap and a 30 s deadline. The word is marked `[[like this]]` in the full message, so the model picks the meaning that fits.
- **Priority:** turn > translation > analysis. `AnalysisWorker::run_first` pauses the analysis and restarts it afterwards. `begin_turn()` drops a translation in progress, and the command then resolves with `null`.
- **Storage:** none. `src/lib/translations.ts` caches translations in memory until the app quits.
- **Quality:** `cargo test live_translate -- --ignored` on 2026-12-07 passed on both models. With the model loaded, a message took about 1–2 s and a word 0.3–0.8 s. Known gaps: both models translate one word of an idiom literally ("arm" in "an arm and a leg"); for the whole message, gemma4:12b-mlx gives the idiom's meaning and ornith:9b stays literal. ornith:9b also confuses the verb and noun "can" in one message. Asking the model to name the whole expression first didn't help and was up to twice as slow.

**Session summary (M4.8, `tutor/summary.rs`, `prompts/session_summary_v1.md`).** `end_session` only marks the session ended and nudges the background worker, so it never waits on the LLM. After processing pending analyses, the worker summarizes sessions that meet all of these conditions:
- the session ended in the last 7 days and has no summary;
- the learner said something;
- no messages are still `pending`, so the summary can mention the session's real corrections.

The summary is 3–4 plain-text sentences written at the learner's level: what they talked about, one thing done well, and one or two things to practice. It is saved to `sessions.summary` and announced with `session://summary { sessionId, summary }`. A failed summary is retried on the next app start, not in a loop.

**Continuing an ended session.** "+ New chat" still ends the open session, so its summary gets written. Ended sessions are not read-only, though: the ended view offers "Continue it", and the next message saved in that session (`text_turn`, or a `voice_turn` that heard speech) calls `sessions::reopen`. That clears `ended_at` and `summary`, so a fresh summary covering the new messages is written the next time it ends. This lets a learner go back to an earlier subject or language.

**Archiving and deleting.** Each sidebar row has Archive and Delete on hover. Archiving sets `archived_at` and ends the session (so it still gets a summary); the sidebar moves it under "Archived (n)" in its language section, and it still counts toward progress. Unarchive clears `archived_at`; continuing an archived chat (`sessions::reopen`) unarchives it too. Delete asks first, then removes the session row: its messages, words, corrections and topic links cascade, while vocabulary and error patterns stay (they describe the learner, not one chat). The analysis worker skips a message whose chat was deleted mid-analysis.

**Voice activity detection (M5.1, `vad/`).** The mic capture can hand a live copy of its mono chunks (device rate) to a *tap* channel. A `yappa-vad` thread per recording owns the detector and exits when the recording stops and the channel closes:
- `StreamResampler` (`audio/resample.rs`) brings the chunks to 16 kHz with a moving average plus linear interpolation. That is cheap and good enough for speech/silence; Whisper still gets the full-quality rubato resample of the whole clip.
- Audio is cut into 512-sample (32 ms) frames, and `SpeechModel::probability` scores each one. `SileroVad` runs Silero v6 with ONNX Runtime (`ort`, one thread). Its inputs are the frame with 64 samples of context from the previous frame, the recurrent `state [2,1,128]`, and `sr`.
- `VadMachine` turns probabilities into `SpeechStart` / `SpeechEnd` using hysteresis (start ≥ `startThreshold` 0.5, silence < `endThreshold` 0.35). Speech must last `minSpeechMs` (250) to count, and `endSilenceMs` (900) of silence ends it. An utterance also ends after `maxSpeechMs` (30 s), so background voices or steady noise can't keep a turn open. These values are the `vad` settings section.
- Transitions are emitted as `vad://state { speaking }`. Voice detection is used only when the Silero model is installed (catalog id `silero-vad`, kind `vad`, 2.2 MB, pinned to v6.3 on GitHub, MIT). Without it, push-to-talk works as before.

**Hands-free mode (M5.2).** Turning on `vad.handsFree` (the toggle in the conversation header) switches the talk button for a hands-free loop. The UI drives the loop and reuses the push-to-talk commands:
1. When the conversation is idle, the UI calls `start_recording(handsFree: true)`. This requires the Silero model. The mic opens with a capture **gate** (`Arc<AtomicBool>`): until voice detection fires `SpeechStart`, the capture buffer keeps only the last `PREROLL` (1 s). Waiting silently therefore never fills the 60 s cap, and Whisper doesn't get long silence. The pre-roll keeps the first word, which begins before detection fires.
2. While `Speaker::is_speaking()` is true, the tutor is talking. That covers audio still queued or playing, and a reply still being synthesized (a worker counter, so the gaps between sentences count). The VAD then listens in a stricter mode, because the tutor's own voice can leak back into the mic (see barge-in below).
3. `vad://state { speaking: false }` after speech makes the UI call `stop_recording`, and the turn runs exactly like push-to-talk, including `analysis.nudge()`. Then the UI is idle again, so it listens again.
- "Send now" ends a turn by hand when background noise keeps it from ending on its own.
- Typing while the mic waits cancels the listen first.
- If `start_recording` fails, the UI turns hands-free off instead of retrying in a loop.
- The waiting state (`listening`) doesn't count as busy.

**Barge-in (M5.3).** In hands-free mode the mic stays open while the tutor speaks. The listener checks the speaker for every chunk and chooses a `Listen` mode:
- `Normal`: the tutor is silent.
- `OverTutor`: the tutor is talking and `vad.bargeIn` is on (default). Speech must pass a stricter rule: probability ≥ `bargeInThreshold` (0.85, never laxer than the normal start) for the hold-off `bargeInMs` (320 ms since M7.5; 400 ms before, and installs that saved their vad settings keep it), because echo from speakers usually scores lower and in shorter bursts.
- `Muted`: the tutor is talking and barge-in is off, **or** the output is the computer's own speakers (`devices::output_is_built_in_speakers`: the default output is CoreAudio transport `BuiltIn` and its data source isn't headphones, `hdpn`) **and** echo cancellation isn't running. Every frame counts as silence (the M5.2 behavior). On a MacBook, the built-in mic hears the speakers as clearly as the learner, and Silero scores clean TTS speech well above 0.85, so no threshold separates them without echo cancellation. This is checked per recording, so plugging in headphones takes effect on the next turn. `ListenMode::new(barge_in, open_speakers && !echo_cancelled)`.

**Echo-cancelled hands-free (M7, macOS).** On built-in speakers, hands-free mode runs the mic and the tutor's voice through Apple's Voice Processing I/O unit (`audio/voice_io.rs`), which removes the tutor (and the rest of the Mac's own output) from the mic. Barge-in then works without headphones:
- **When:** `start_recording(handsFree: true)` asks `voice_io::wanted(barge_in, open_speakers, mic_is_default)`. The unit always opens the system default input, so a mic chosen in Settings must be the default (`devices::is_default_input`). Barge-in off doesn't need it (the mic is muted over the tutor anyway), and headphones have no echo to cancel.
- **Lifecycle:** the same as `MicHold`. `start_recording` starts a `VoiceIo` (kept in `AppState.voice_io`) and calls `speaker.set_output(Some(io.output()))`. `release_mic` (hands-free off, or the chat closes) switches the speaker back to rodio and only then drops the engine, so no clip is left on it. Push-to-talk turns it off too, so normal playback keeps rodio's full quality and never ducks other apps.
- **Playback:** `Playback` hands clips to an `Output` backend: `RodioOutput` (default) or the engine's clip queue. The `pending`/`generation` bookkeeping, `Playing`/`Idle` events and `Speaker` above it are unchanged. `set_output` stops what's playing first, and a small mutex orders `enqueue` against `stop`, so a cleared clip never reaches a backend. Clips are resampled to 48 kHz on the caller's thread. The render callback copies samples, and each finished clip goes back to the engine thread over a channel, where it's freed and its `done` runs. Nothing is allocated, freed or emitted on CoreAudio's real-time thread.
- **Mic:** each recording attaches the existing capture `Sink` (level meter, VAD tap, gate, pre-roll, 60 s cap) to the engine's `SinkSlot` with `capture::start_on`. `stop()` (or dropping the recording) detaches it, but only its own sink, never a newer one.
- **Threading:** the `AudioUnit` isn't `Send`, so the engine thread creates, owns and drops it, like cpal and rodio streams. `VoiceIo` is the `Send + Sync` handle.
- **Ducking:** while the unit runs, macOS lowers other apps' audio. We ask for the minimum (`kAUVoiceIOProperty_OtherAudioDuckingConfiguration`, `Min`, macOS 14+), and the copy in Settings says so.
- **Fallback:** if the unit fails to start, the error is logged, playback stays on rodio, the recording uses cpal, and `ListenMode` mutes the mic over the tutor (the pre-M7 behavior). On other platforms `VoiceIo::start` always fails this way. Windows will use its own system AEC (see PLAN.md → Later).

`vad::ListenMode` picks the mode per chunk and keeps the tutor's mode for `ECHO_TAIL` (500 ms) after playback ends, because the output buffer, the room's reverb and the mic buffer lag behind `is_speaking()`. Without the tail, the end of the tutor's last word was judged by the looser normal rule.

**Echo measurements (M7.1, `audio/echo.rs`).** `cargo test live_echo -- --ignored --nocapture` plays 13 tutor replies (macOS `say`, voice Samantha) on the default output while recording the default mic. During the last 3, a second voice (Daniel, played as other audio) says "Wait, sorry, can I ask you something?" 40% of the way in, standing in for the learner. Silero scores the recording, and the harness reports what the `OverTutor` rule would do: the peak probability, the longest run ≥ `bargeInThreshold`, false barge-ins on the tutor's own voice, and the time to detect the talk-over. The pass bar for echo cancellation is no false barge-ins over the 10 quiet replies and talk-over detected within ~600 ms. Each echo-cancelled path is a `Rig` in the same harness.

| Path (MacBook Pro speakers, volume 31%, 2026-12-02) | Peak | Longest run ≥ 0.85 | False barge-ins (10 replies) | Talk-over detected |
|---|---|---|---|---|
| Raw mic (cpal + rodio, no AEC) | 1.00 | 3616 ms | 13 | 0 of 3 (echo already fired) |
| A: Voice Processing I/O (`YAPPA_ECHO_RIG=voice-io`) | 1.00 | 416 ms | 1 | 3 of 3: 2720, 1856, 1600 ms (a person talking; includes reaction time) |
| B: AEC3 (`sonora` 0.3, offline over the raw take) | 0.81 | 0 ms | 0 | 2 of 3: 2592 ms, missed, 2400 ms (same) |

`YAPPA_ECHO_HUMAN=1` tells a person to talk over the last 3 replies instead of playing the stand-in voice. Voice Processing I/O cancels **all** of the Mac's own output, not just its own stream, so a stand-in voice from the same speakers is erased too and can't measure talk-over on that path. The learner never comes out of the speakers, so that's the behavior we want.

**Decision (M7.2): Voice Processing I/O (option A).** Both cancellers cut the echo from 13 false barge-ins to 0–1. The difference is double-talk: AEC3 suppressed the person along with the echo (one line missed, ~2.5 s for the others), while Voice Processing I/O caught all three, faster. It's also Apple's canceller, tuned for MacBook speakers and mics, and needs no new crates: `coreaudio-rs` and `objc2-audio-toolbox` are already in the tree via cpal. The costs: the tutor's audio must go through the same unit (`audio/voice_io.rs`), not rodio, while it's on, and macOS ducks other apps' audio while it runs (we ask for `AUVoiceIOOtherAudioDuckingLevel::Min`, macOS 14+). So it runs only in hands-free mode on built-in speakers, and push-to-talk keeps full-quality rodio playback. The AEC3 spike (sonora) was dropped and isn't a dependency. Windows will use its own system AEC (the `Communications` audio category) rather than a Rust port. With echo cancelled, the strict barge-in rule (0.85 for 400 ms) is what slows talk-over detection; M7.5 tunes it.

**Tuning (M7.5).** Three hands-off voice-io runs put every remaining false barge-in in the same place: one ~0.5–1 s burst, 1.4–1.6 s into the **first** reply after the unit starts, while the canceller adapts to the room. None came later. So `voice_io::WARMUP` (2.5 s of tutor audio played through the unit) keeps the mic muted over the tutor until the canceller has settled (`VoiceIo::settling()` → `ListenMode::next_settling`). The learner is always heard when the tutor is quiet. The harness mirrors this (`Rig::warmup`) and prints a sweep of thresholds × hold-offs from one take, plus Whisper's transcript of each barge-in's 1 s pre-roll and the 2.5 s after it.

| Voice-io, a person talking, warm-up on (2026-12-02) | Peak | False barge-ins (10 replies) | Talk-over (from the prompt, incl. reaction time) |
|---|---|---|---|
| 0.85 / 400 ms (old default) | 0.75 | 0 | 1696, 1184, 1824 ms |
| **0.85 / 320 ms (new default)** | 0.75 | 0 | 1600, 1088, 1056 ms |
| 0.85 / 256 ms | 0.75 | 0 | 1536, 1024, 992 ms |
| any threshold 0.5–0.85 / 512 ms | 0.75 | 0 | ~1.8–2.9 s |

- **Threshold:** after the warm-up the leftover echo never reached 0.75, so 0.5–0.85 all gave zero false barge-ins with the same latency. `bargeInThreshold` stays 0.85, the most margin for headphones and the warm-up's edge.
- **Hold-off:** only the hold-off changes latency, and 512 ms and up miss the start of the line (more than 2 s). `bargeInMs` is now 320 ms, about 64 ms slower than 256 ms, but it still outlasts a single short echo blip. Minus a ~0.5–0.7 s reaction time, that's detection about 0.4–0.6 s after the learner starts talking, which meets the ~600 ms bar.
- **Pre-roll:** all three transcripts held only the learner ("Wait, sorry, can I ask something?"), with none of the tutor's words, so the 1 s pre-roll stays.
- **ECHO_TAIL:** 500 ms is kept. No false starts landed in any reply's tail.

When `SpeechStart` fires while the tutor is speaking, the VAD thread calls `speaker.stop()` (TTS cancelled, queue cleared), arms the gate and emits `vad://state { speaking: true, bargeIn: true }`. The turn then continues like any hands-free turn. Echo is the main risk. On a Mac's built-in speakers it's cancelled (above). With headphones there is none. External speakers aren't detected or cancelled, so they're at the learner's risk, and Settings explains this.

**Microphone choice and Bluetooth mics.** Settings → Microphone stores `audio.inputDevice` (a cpal `DeviceId` string such as `coreaudio:<uid>`). `null` means the system default, and a chosen mic that isn't connected falls back to the default (`audio/devices.rs`). Opening a Bluetooth headset's mic (e.g. AirPods) switches it from the high-quality playback profile (A2DP) to the headset profile, and closing it switches back a few seconds later. Each switch is an audible dropout. With per-turn recordings that meant two switches per turn, and the switch back landed while the tutor was talking. So in hands-free mode, `start_recording` first opens a `capture::MicHold`: a second, sample-discarding input stream on the same mic, opened only when the mic is Bluetooth. It stays open until the UI calls `release_mic`, which happens when hands-free is switched off or the chat closes. Per-turn recordings then open and close without moving the headset's profile, and the tutor plays at headset quality for the whole conversation. To get full-quality tutor audio, the learner picks the built-in mic and keeps the headphones for output. cpal doesn't report the transport type on macOS, so `devices.rs` asks CoreAudio directly (`kAudioDevicePropertyTransportType`). On other platforms a mic is never treated as Bluetooth for now.

Limits:
- The mic re-opens once `stop_recording` returns, which is when the reply text is complete. If the first sentence starts playing while the LLM is still streaming, it can't be interrupted. Replies are 1–3 sentences, so this window is short.
- With external speakers (no echo cancellation), the 1 s pre-roll kept at a barge-in may contain the end of the tutor's sentence. On echo-cancelled built-in speakers, the canceller removes it.

**Hardware presets and first-run wizard (M5.4, `hardware.rs`).** `sysinfo` (0.40, `system` feature only) reads total RAM, the CPU brand ("Apple M2 Pro"), the architecture and the core count. Memory decides the tier, because the LLM and Whisper both live in RAM (and on Apple Silicon that RAM is also the GPU's):

| Preset | Recommended when | Whisper | Tutor LLM budget |
|---|---|---|---|
| Light | < 14 GiB | `whisper-base.en` | ≤ 4.5B parameters |
| Balanced | 14–30 GiB | `whisper-small.en` | ≤ 9.5B |
| Quality | ≥ 30 GiB | `whisper-medium.en` (1.5 GB) | ≤ 14.5B |

Presets name English-only (`.en`) Whisper models for English. From M6 each preset also has `whisper_multilingual` (Light `whisper-small`, Balanced and Quality `whisper-large-v3-turbo-q5_0`), used for the other languages. The catalog also has multilingual models: `whisper-base`, `whisper-small`, `whisper-large-v3-turbo-q5_0` (574 MB, the pick for other languages on Apple Silicon) and `whisper-large-v3-turbo`. Each catalog entry lists the languages it handles (`*` = any), and `start_recording` refuses a model that doesn't support the session's `target_lang`. When a second language ships, the presets should pick a multilingual model for it.

Without GPU speech (Whisper uses Metal only on Apple Silicon) or with fewer than 6 cores, the recommendation steps down one tier. The budget caps even Quality at a mid-sized model, because a conversation needs quick replies. Presets don't name Ollama tags, which change too often. Instead, `pick_llm` suggests the largest *installed* chat model (by Ollama's `parameter_size`) that fits the budget and is at least 1B. `run_hardware_check` returns the hardware, the recommendation, every preset with its suggestion, and `llmError` when Ollama can't be reached, so the wizard still works without Ollama.

The wizard (`SetupWizard.tsx`) shows when `setup.completed` is false and no tutor model is set. Installs from before M5.4 already have a model, so they skip it (they add languages with "+ Add a language"). Step 1 (M6.12) asks "What do you want to practice?": a flag grid with multi-select, a level per chosen language ("I'm not sure" saves A2), and the native language. Step 2 shows the hardware and the three presets, with the recommended one selected. Step 3 offers the tutor model (suggestion preselected, or how to install one with a Retry) and the Whisper picker with the preset's model highlighted (license, then download), then one row per chosen language: the speech model it will use (the frontend mirrors `stt::resolve_model`: the global pick if it handles the language, else the preset's multilingual model) with its download state, and the voice from `get_tts_info(lang)` ("macOS voices · Luciana ✓", or the reason there's none, which for a system voice says where to install one). Finishing or skipping sets `setup.completed`. Finishing also calls `set_up_languages(nativeLang, languages)` and saves `llm.model`, `stt.whisperModel` and `setup.preset`. `profiles::set_up_languages` runs in one transaction: it sets the native language, adds or re-levels each choice, makes the first one active, and removes an unchosen language only when it has no conversations (so a fresh install's seeded English row goes, and nothing with chats is ever deleted). Skipping leaves the languages as they are (English).

**Tutorial (M14, `Tutorial.tsx`).** Four slides with drawn examples, in a native modal `<dialog>`. It isn't a tour over the real controls, because those only exist inside a conversation and a new learner has none. `App` opens it when the wizard is finished or skipped, and at launch when `setup.tutorialSeen` is false, the wizard isn't due and there are no conversations (so learners from before M14 don't get it on update). That is decided once at load, so deleting the last conversation doesn't open it. Closing it any way saves `setup.tutorialSeen`. Settings → General → "Show tutorial" reopens it, possibly over a conversation: it then stops the tutor's voice and passes `handsFree = false` to `ChatView` while it's open (the mic closes, the setting stays). Hold-to-talk ignores Space while any dialog is open (`PushToTalk.tsx` looks for `aria-modal` or an open `<dialog>`).

**Threading.** `cpal` audio streams are not `Send` (they can't move between threads), so capture runs on its own OS thread. It is controlled through a channel. Playback is the same: `rodio`'s output stream lives on a dedicated thread. Everything else is async on Tauri's tokio runtime.

**Thinking models.** Some local models (qwen3.x, ornith) are "thinking" models. Chat requests send `think: false` so that reasoning tokens never reach the UI or TTS.

## Interface language (M15)

The interface (not the tutor) is translated into English and Brazilian Portuguese. It is separate from the native language, which drives explanations and translations.

- **Setting:** `Settings.ui.language`: `"system"` (default), `"en"` or `"pt-BR"`. `"system"` uses the computer's language, read in Rust with `sys-locale` (`locale::system`, command `get_system_language`), because a bundled webview's `navigator.language` may not match the Mac's. Any Portuguese gives pt-BR; anything else English.
- **Messages:** `src/i18n/en.tsx` defines the `Messages` type, and `pt-BR.tsx` must match it, so a missing text fails `yarn typecheck`. Texts with values are functions, so each language owns its word order and plurals. No i18n library: a small store (`useSyncExternalStore`) gives `useMessages()` to components and `messages()` to other code. `App` sets the language before the first render and keeps `<html lang>` in step. An ESLint rule flags text written directly in JSX.
- **Formatting:** dates, numbers and sizes use `locale()`; language names come from `Intl.DisplayNames` (`languageView` has `name` and `inSentence`, which is lowercase in Portuguese).
- **Errors:** problems the learner can fix are `AppError::User(UserError)`, sent as `{ kind, message, code, params }` (`ErrorPayload`, also used in `LlmStatus.error`, `TtsInfo.error` and `tts://error`). Language params are codes. `errorMessage()` in `src/lib/ipc.ts` writes the sentence from `messages().errors.codes`; other errors show a translated lead-in and the English detail. `message` is always English, for logs.
- **Text from Rust:** model descriptions, license summaries and starter mistakes stay English in Rust (mistakes also feed the prompts). `src/i18n/catalog/<lang>.json` translates them by id, and by practice language and key for mistakes, so saved progress shows translated too. Mistakes the model named itself keep its wording.
- **macOS:** `menu.rs` builds the whole menu with labels per language and rebuilds it when `update_settings` changes the language. The permission prompts come from `locales/<lang>.lproj/InfoPlist.strings`; macOS picks them by the Mac's language, not Yappa's setting, and only in a bundled build.
- **Not translated:** the tutor's replies and prompts, saved corrections and summaries, product and voice names, and raw details from Ollama, Google or the OS.

## Frontend ↔ backend contract

Tauri 2 has two push mechanisms. We use each for what it's good at:
- **`tauri::ipc::Channel<T>`**: an ordered, per-call stream, passed as a command argument. We use it for everything tied to one request: token deltas, the transcript, turn status.
- **`app.emit()` global events**: for app-wide state that isn't tied to one call.

| Command (invoke) | Purpose | Streams back via |
|---|---|---|
| `get_app_info` | version, data dir, DB path (M0) | – |
| `get_system_language` | the computer's interface language, `"en"` or `"pt-BR"` (M15) | – |
| `get_settings` / `update_settings` | typed settings | – |
| `list_llm_models` | Ollama `/api/tags` | – |
| `check_llm` | is the LLM provider reachable? (`LlmStatus`, never fails; drives the banner, M5.6) | – |
| `start_session(target_lang)` / `end_session` / `list_sessions` / `get_session_messages` | conversation lifecycle; `target_lang` must be a learner language (M6) | – |
| `archive_session(session_id, archived)` / `delete_session(session_id)` | archive (also ends it) or unarchive a conversation; delete it for good | – |
| `send_text_message(session_id, text, channel)` | text turn (M1) | `Channel<TurnEvent>` |
| `start_recording(session_id, hands_free)` / `stop_recording(session_id, channel)` / `cancel_recording` | voice turn (M2+; hands-free M5.2) | `Channel<TurnEvent>`, event `vad://state` |
| `stop_playback` | interrupt TTS | – |
| `list_input_devices` / `release_mic` | Settings mic picker (`InputDevice`, with `bluetooth`); release the hands-free Bluetooth mic hold | – |
| `replay_message(message_id, slow)` | re-speak a tutor message (stops anything playing). Tutor audio isn't stored, so it is re-synthesized. `slow` = 0.75×: the engine's own speed when `capabilities().speed`, otherwise a pitch-preserving WSOLA time-stretch of each clip (`audio/stretch.rs`, hand-written, no GPL). Logic in `tutor/replay.rs` | event `tts://state` |
| `translate_message(message_id)` / `translate_word(message_id, start, end)` → `string \| null` | a tutor message, or the word at those JS string offsets, in the native language; `null` when a turn took the model (M12) | – |
| `list_models` / `get_models_overview` / `download_model(id)` / `delete_model(id)` | model manager (overview: install dates + disk usage, M5.5) | event `models://progress` |
| `get_session_corrections(session_id)` / `get_progress_summary(target_lang)` | M4 | – |
| `run_hardware_check` | hardware, recommended preset, suggested tutor model per preset (M5.4) | – |
| `list_languages` | supported packs: code, name, native name, flag (M6) | – |
| `list_languages` → `LanguageInfo[]` | the supported packs, for the add-a-language picker (M6.3) | – |
| `list_speech_models_by_lang` → `LanguageSpeechModel[]` | per learner language: resolved Whisper model id, name, source, installed (M6.5) | – |
| `list_learner_languages` / `add_learner_language(lang, cefr)` / `update_learner_language(target_lang, cefr_level)` → `LearnerLanguage` / `set_active_language(target_lang)` → `Profile` | per-language levels, active section (M6; the last two since M6.2) | – |

M6 signature changes: `start_session(target_lang)`, `get_progress_summary(target_lang)` and `start_recording(session_id, hands_free)` (done in M6.2), then `get_tts_info(lang)` and `preview_voice(lang, voice)` (M6.6). `SessionListItem` gains `targetLang`. Prompts (tutor, analysis, summary) get the profile through `profiles::for_language(profile_id, session.target_lang)`, which carries that language's level and falls back to B1 with a warning if the row is missing. TS mirrors in `src/lib/ipc.ts`:

```ts
export interface LanguageInfo { code: string; name: string; nativeName: string; flag: string }
export interface LearnerLanguage { profileId: string; targetLang: string; cefrLevel: CefrLevel; addedAt: string; lastUsedAt: string | null }
// Profile.targetLang = active language; Profile.cefrLevel = that language's level (compat)
// SessionListItem.targetLang: string
// Settings.stt.modelByLang / tts.engineByLang / tts.voiceByLang: Record<string, string>
```

`TurnEvent` is a tagged enum: `Transcript{…}`, `TutorDelta{text}`, `TutorSentence{idx,text}`, `PlaybackStarted`, `PlaybackEnded`, `TurnDone{message_ids, latency_ms}`, `Error{…}`. It is serialized with `#[serde(tag = "type")]`, so on the TS side it is a discriminated union. TS types are hand-written in `src/lib/ipc.ts` for now (we could move to `specta` later).

Global events: `models://progress`, `analysis://ready`, `session://summary`, `audio://level` (mic meter, M2), `vad://state` (M5).

## Persistence

- `sqlx` with SQLite. The pool is created at startup at `<app_data_dir>/yappa.db` (`app.path().app_data_dir()`). It sets `foreign_keys = ON`, `journal_mode = WAL`, and `create_if_missing`.
- Migrations live in `src-tauri/migrations/NNNN_name.sql`. `sqlx::migrate!()` embeds them in the binary and runs them on startup. Migrations are append-only: we never edit one that has shipped.
- **Why sqlx's runtime query API and not the `query!` macros:** the macros check SQL at compile time against a live database (or a `.sqlx` offline cache). That adds build friction for contributors. We use `sqlx::query_as::<_, Row>(…)` with `#[derive(FromRow)]` structs instead, and cover queries with tests that use an in-memory DB.
- Timestamps are ISO-8601 UTC `TEXT` (`chrono::Utc::now().to_rfc3339()`). IDs are `TEXT` UUIDv7 (time-ordered, so they sort well in indexes).

### Schema (migration 0001)

These are the tables from the brief, with refinements marked ★.

```sql
learner_profile(id PK, display_name, native_lang, target_lang, cefr_level, created_at)
settings(key PK, value_json, updated_at★)
sessions(id PK, profile_id FK, target_lang, scenario NULL, llm_provider, llm_model,
         started_at, ended_at NULL, summary NULL)
messages(id PK, session_id FK, seq★ INTEGER, role CHECK(user|tutor|system), text,
         audio_path NULL, stt_engine NULL, stt_avg_confidence NULL, latency_ms NULL,
         analysis_status★ CHECK(none|pending|done|failed) DEFAULT 'none', created_at)
         UNIQUE(session_id, seq)
message_words(message_id FK, idx, word, start_ms, end_ms, confidence, PK(message_id, idx))
topics(id PK, target_lang, name, category, UNIQUE(target_lang, name))
session_topics(session_id FK, topic_id FK, relevance REAL, PK(session_id, topic_id))
corrections(id PK, message_id FK, kind CHECK(grammar|vocabulary|naturalness|pronunciation),
            original, suggestion, explanation, severity CHECK(1..3)★, pattern_id FK NULL, created_at)
error_patterns(id PK, profile_id FK, target_lang, key, description, occurrences,
               first_seen, last_seen, status CHECK(active|improving|mastered),
               UNIQUE(profile_id, target_lang, key))
vocabulary(id PK, profile_id FK, target_lang, lemma, first_seen_message_id FK NULL,
           times_used, times_misused, ease REAL DEFAULT 2.5, interval_days DEFAULT 0, due_at NULL,
           UNIQUE(profile_id, target_lang, lemma))
installed_models★(id PK, kind CHECK(stt|tts|vad|llm), name, file_path, size_bytes,
                  sha256, license_id, license_accepted_at, installed_at)
```

### Migration 0002 (M6): per-language levels

```sql
learner_languages(profile_id FK, target_lang, cefr_level CHECK(A1..C2), added_at, last_used_at NULL,
                  PRIMARY KEY (profile_id, target_lang))
-- seeded: INSERT … SELECT id, target_lang, cefr_level, created_at, NULL FROM learner_profile
CREATE INDEX idx_sessions_profile_lang_started ON sessions (profile_id, target_lang, started_at DESC);
```

Why a table instead of one profile per language: native language, display name and (later) preferences belong to the person. A level belongs to the person and a language, and so does the list of languages they study. `learner_profile.cefr_level` stays (migrations are append-only) but is no longer read. `learner_profile.target_lang` is reused to mean the active language.

### Migration 0003: archived conversations

```sql
ALTER TABLE sessions ADD COLUMN archived_at TEXT;  -- NULL = not archived
```

Indexes:
- `messages(session_id, seq)` (covered by the UNIQUE constraint)
- `corrections(message_id)`
- `corrections(pattern_id)`
- `error_patterns(profile_id, status)`
- `sessions(profile_id, started_at DESC)`
- `vocabulary(profile_id, target_lang, due_at)`
- `session_topics(topic_id)`

Refinement rationale:
- `seq` gives a stable message order, because two timestamps can collide.
- `analysis_status` lets M4 retry analysis that failed or was interrupted.
- `severity` is an integer 1–3 so it is easy to sort and aggregate.
- The UNIQUE keys make "upsert pattern / vocab" a single `INSERT … ON CONFLICT DO UPDATE`.
- `installed_models` backs the download manager and records when the user accepted a license.

**Settings storage.** The `Settings` struct is grouped into sections: `engines`, `llm`, `stt`, `tts`, `patterns`, `vad`, `setup` (plus later ones such as `analysis` and `tutor`). Each section is stored as one row (`key = "llm"`, `value_json = {...}`) and has serde defaults, so new fields never break old rows. M6 adds maps keyed by language code (`stt.modelByLang`, `tts.engineByLang` and `tts.voiceByLang`) and an `analysis` section with `explanationLanguage` (`auto` | `native` | `target`, default `auto`). These are engine choices, so they live in settings. `tutor.creativity` (1–5, default 3) picks the tutor's temperature from a fixed table (`TutorSettings::temperature`: 0.5–0.95) and is read on every reply. Facts about the learner (level) live in the DB. Secrets are never stored here.

**API keys (M8.1, `secrets.rs`).** Cloud keys live in the OS keychain through `keyring` 4 (its `v1` API: macOS Keychain, Windows Credential Manager), filed under service `dev.yappa.app` with the provider id as the account (`google-tts`). Only ids in `secrets::PROVIDERS` are accepted. `cloud_key_status` tells the UI whether each provider has a key and `set_cloud_key(provider, key | null)` saves or removes one; no command ever returns a key. Keychain calls block (macOS may show an access prompt, for example after a dev rebuild changes the binary's signature), so commands run them in `spawn_blocking`. Each key is read from the keychain once per run and then kept in memory (`set`/`delete` update that copy), because macOS asks for the password on every read by a binary it doesn't trust yet (a live test or a freshly rebuilt dev app). Engines ask `secrets::get` when they need a key, so saving or removing one takes effect without rebuilding them.

## Models on disk

```
<app_data_dir>/
  yappa.db
  models/whisper/ggml-base.en.bin
  models/vad/silero_vad.onnx            (M5)
  audio/<session_id>/<message_id>.wav   (optional user recordings)
```

`models/registry.rs` is a static catalog. Each entry has an id, URL, size, sha256, license id/name/URL, and a short license summary. A download writes to a `*.part` file, streams progress events, verifies the sha256, then renames the file into place. Downloads are refused until the user accepts the license in the UI. Ollama-served models (the LLM and Phonon) are pulled by Ollama itself. The app shows the pull command or calls `/api/pull`, after showing the license.

**Model manager page (M5.5, `ModelsPage.tsx`).** It opens from the sidebar next to Progress and has two parts:
- **Yappa's catalog models**, grouped by kind. Each row shows size, license (expandable summary and URL), download date, and Download (license dialog first) or Delete (inline confirmation). Models Yappa currently relies on are marked "In use", and deleting one says what stops working: the selected Whisper model, or Silero while hands-free is on.
- **The disk total**, from `get_models_overview`: the bytes actually under `<app_data_dir>/models`, so leftover `.part` files count too.

Tutor models are listed read-only from Ollama (size, parameters, "In use"), with `ollama rm` for removal: Ollama owns those files.

**Errors and status (M5.6).** Errors from user actions (a failed turn, a failed download, a TTS error) show as toasts from `lib/toast.ts`, a small global store that any handler can push to, rendered by `<Toaster />`. Errors that replace a page's content (a page that couldn't load) stay inline. `useLlmStatus` in `LlmBanner.tsx` calls `check_llm` on start, on window focus, after a failed turn, and every 5 s while the provider is down. While it's down, a banner above the main area says so, with the provider's own reason and a Retry button; it clears itself once Ollama answers.

**Ollama address (M13).** `llm.ollamaUrl` is the base URL for both `OllamaProvider` and `OllamaTts`. `update_settings` passes it through `llm::ollama::normalize_url`, which follows `OLLAMA_HOST`'s rules: a bare host means `http` and port 11434, and a full URL keeps its scheme's port and path. Credentials in the URL are rejected, because settings are plain text. An unreachable address is still saved (the server may just be off), and the UI then shows the `check_llm` result. macOS asks for Local Network access on the first connection to a LAN address (`NSLocalNetworkUsageDescription`).

## Builds and releases (M10)

- **Platforms:** macOS Apple Silicon and Windows x64. `whisper-rs`'s `metal` feature is enabled only under `[target.'cfg(target_os = "macos")'.dependencies]` (Cargo merges it with the base entry), so Windows builds whisper.cpp for the CPU. GPU Whisper on Windows (`vulkan`/`cuda`) is a later option. macOS-only code (`say`, Voice Processing I/O, mic transport type) is behind `cfg(target_os = "macos")` with fallbacks elsewhere.
- **CI** (`.github/workflows/ci.yml`): frontend typecheck, lint and format on Ubuntu; `cargo fmt --check`, `clippy -D warnings` and `cargo test` on `macos-latest` and `windows-latest`. Node 24 (the last line that ships Corepack). The Rust jobs run `yarn build` first, since `generate_context!` needs `dist/`.
- **Releases** (`.github/workflows/release.yml`): a `v*` tag runs `tauri-apps/tauri-action` on both runners (`--bundles dmg` / `--bundles nsis`) and uploads to a draft GitHub Release named after `tauri.conf.json`'s version. With the repo public, hosted runners and release assets cost nothing.
- **Signing:** none yet. macOS builds are ad-hoc signed (`APPLE_SIGNING_IDENTITY=-`), so Gatekeeper asks for "Open Anyway" but doesn't call the app damaged; Windows shows SmartScreen. Later: Developer ID + notarization (secrets in the workflow) and Azure Trusted Signing.

## Licensing watch-list

| Dependency | License | Note |
|---|---|---|
| whisper.cpp / whisper-rs | MIT / Unlicense | OK |
| Whisper ggml models | MIT | OK |
| Silero VAD model | MIT | OK |
| `sysinfo` | MIT | OK |
| ONNX Runtime (via `ort` 2.0.0-rc.15) | MIT | OK. `ort` downloads prebuilt binaries at build time and links them statically on macOS, so there is no dylib to bundle. |
| Phonon `phonon` tag (31M English, via Ollama) | Apache-2.0 | Verified via `/api/show`. Not bundled. ⚠️ The `phonon:40m-*` tags are CC BY-NC 4.0 (non-commercial): don't default to them. |
| Phonon `40m-*` / `multilingual` tags | CC BY-NC 4.0 | ⚠️ Non-commercial. Covers es/pt/fr/de, **not Italian**. `phonon:es` / `phonon:pt` / `phonon:de` are opt-in per language (never the default, pulled by the learner, license named in the error). |
| macOS system voices (`say`, M6) | OS component | OK. Not bundled or linked; we run `/usr/bin/say`. Enhanced/Premium voices are downloaded by the user in System Settings. |
| `flag-icons` SVGs (M6) | MIT | OK. A few SVGs vendored with the copyright notice. |
| Tutor LLMs (via Ollama) | per model | Not bundled. The learner picks and pulls them; the wizard only suggests an installed model. Check a model's license before naming it as a recommendation in docs. |
| Language packs (prompts, examples, pattern lists) | MIT (ours) | Written for Yappa; no third-party corpora or word lists. |
| Supertonic 3 (not used) | OpenRAIL-M weights, MIT code | Use restrictions, and the vendor is reportedly winding down. Revisit later. |
| Piper / Kokoro via sherpa-onnx | Apache/MIT models, **but phonemization uses espeak-ng (GPL-3)** | ⚠️ **Must be resolved before the Windows TTS milestone.** Options: a non-GPL G2P, a separate GPL process, or a dynamic-link analysis. |
