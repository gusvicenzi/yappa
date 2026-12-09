# Yappa — Plan

Each task becomes one commit. Before every commit, run: `cargo fmt`, `cargo clippy -- -D warnings`, `yarn typecheck`.
Each milestone ends with a **Try it** check that runs with `yarn tauri dev`.
Tasks marked 🔎 must check the current docs (Context7 / web) before any code is written.
Tasks marked 🙋 need you to do something; the exact command is listed below.

## Prerequisites (you, before M0)

1. Install Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, then restart the shell (adds `rustc`, `cargo`, `clippy`, `rustfmt`).
2. Install CMake (whisper-rs builds whisper.cpp from source; needed for M2): `brew install cmake`.
3. Enable Corepack for Yarn 4: `corepack enable`.
4. Ollama is already running (0.40.19) ✅. For M1, pick a chat model you already have (e.g. `ornith:9b`). For M3, run `ollama pull phonon`.

Facts verified on 2026-12-01:
- Ollama `/v1/audio/speech` exists locally (it returns "model not found" until Phonon is pulled).
- Phonon outputs `wav` or `pcm` (16-bit mono, 24 kHz). Voices include Zoey, Easton, and Freya. It has **no speed control**, so speed is capability-gated (your decision).
- Input is capped at 4,096 chars.
- whisper-rs latest is 0.16.0; 0.15.0 was yanked.
- create-tauri-app 4.7.x scaffolds React 19.

---

## M0 — Skeleton

- [x] **M0.1** 🔎 `git init`, `.gitignore`, MIT `LICENSE`, `README.md` stub. Pin Yarn 4 (`packageManager`, `.yarnrc.yml` with `nodeLinker: node-modules`).
- [x] **M0.2** 🔎 Scaffold Tauri 2 + React + TS + Vite with `yarn create tauri-app`. Set app id `dev.yappa.app` and window title "Yappa".
- [x] **M0.3** 🔎 Add Tailwind (current Vite plugin setup), a `yarn typecheck` script (`tsc --noEmit`), Prettier, and ESLint (flat config).
- [x] **M0.4** Create the Rust module layout (`audio/ stt/ tts/ llm/ db/ tutor/ commands/ models/`), plus `error.rs` (`AppError` via `thiserror`), `state.rs`, and `tracing` logging.
- [x] **M0.5** Define the three engine traits and their shared types. Add `Stub*` impls and an `EngineRegistry` that picks impls from settings. Add a unit test per stub.
- [x] **M0.6** 🔎 Add `sqlx` (sqlite, runtime-tokio) and migration `0001_init.sql` with the full schema and indexes from ARCHITECTURE.md. Open the pool in `app_data_dir` on startup and run migrations. Add a test that migrations apply to `sqlite::memory:`.
- [x] **M0.7** Add a `Settings` struct (sectioned, serde defaults), a settings repo (load/save), and the `get_settings` / `update_settings` / `get_app_info` commands. On first run, seed a default `learner_profile` (en target, B1).
- [x] **M0.8** Hello screen: show the app version, DB path, and active engine ids (from `get_app_info`).

**Try it:** `yarn tauri dev` opens the "Hello" screen showing the DB path, and `~/Library/Application Support/dev.yappa.app/yappa.db` exists with all tables (`sqlite3 … .tables`).

## M1 — Text chat with Ollama

- [x] **M1.1** 🔎 Add `OllamaProvider::list_models` (`GET /api/tags`) and a `list_llm_models` command. Use `reqwest` with timeouts. If Ollama isn't running, return a clear "Ollama not running" error.
- [x] **M1.2** 🔎 Add `OllamaProvider::chat_stream` (`POST /api/chat`, NDJSON streaming, `think: false`), parsed into a `BoxStream<ChatDelta>`. Test against a recorded NDJSON fixture.
- [x] **M1.3** Add `prompts/tutor_system_v1.md` and `tutor/prompt.rs` (fills target/native language and CEFR). Include unit tests for the rendered prompt. The prompt covers: short replies (1–3 sentences), always ending with a question, no corrections, no markdown.
- [x] **M1.4** Add DB repos for sessions and messages (create session, append message with `seq`, list sessions, get messages). Add the `start_session` / `end_session` / `list_sessions` / `get_session_messages` commands.
- [x] **M1.5** Add `tutor::orchestrator::text_turn`. It saves the user message, builds the history, streams tokens to `Channel<TurnEvent>`, then saves the tutor message with `latency_ms`. Add the `send_text_message` command.
- [x] **M1.6** UI: chat view (message list, input, streaming bubble), a session sidebar, a model picker in settings, and a CEFR level selector.
- [x] **M1.7** Post-process the tutor output to strip any leftover markdown (`*`, `#`, list bullets) before saving/TTS. This is a safety net in case the prompt is ignored.

**Try it:** pick a model and type "I goes to the park yesterday". You get a streamed short reply that ends in a question. Quit, relaunch, and the conversation is still there.

## M2 — Voice in (push-to-talk)

- [x] **M2.1** 🔎 Add `audio::capture`: a dedicated thread owns the `cpal` input stream on the default device's native config, buffers f32 mono, and is controlled via a channel (start/stop/levels). Emit `audio://level` for a mic meter.
- [x] **M2.2** 🔎 Resample to 16 kHz mono with `rubato`. Unit-test it with a synthetic sine.
- [x] **M2.3** 🔎 macOS mic permission: `src-tauri/Info.plist` with `NSMicrophoneUsageDescription`, plus the entitlement `com.apple.security.device.audio-input` for signed builds. 🙋 Grant mic access on first prompt (in dev, macOS attributes it to your terminal app).
- [x] **M2.4** 🔎 Add the model registry and download manager (`models/`): catalog entries for `ggml-base.en` and `ggml-small.en` (URL, size, sha256, MIT license). Stream to `.part`, verify sha256, rename, and record in `installed_models`. Add a `models://progress` event and a license-accept dialog in the UI.
- [x] **M2.5** 🔎 Add `WhisperStt` (whisper-rs 0.16, `metal` feature): load the model once (lazy, cached in state), run with token timestamps in `spawn_blocking`, and merge tokens into words with start/end ms and confidence = mean token probability. Test it on a short bundled test WAV (a public-domain clip, test-only).
- [x] **M2.6** Add `tutor::orchestrator::voice_turn` with the `start_recording` / `stop_recording` commands. It transcribes, saves the message plus `message_words` (`stt_engine`, `stt_avg_confidence`), then reuses the text-turn LLM path.
- [x] **M2.7** UI: hold-to-talk button (mouse + Space key), recording indicator and level meter, and a transcript bubble with words tinted by confidence (tooltip shows the value). Add a Whisper model selector in settings.

**Try it:** hold the button and say a sentence. You see the transcript with low-confidence words highlighted, then a streamed tutor reply.

## M3 — Voice out

- [x] **M3.1** 🔎 🙋 Run `ollama pull phonon` (after the app shows Phonon's license). Add `OllamaTts::synthesize` (`POST /v1/audio/speech`, `response_format: "pcm"`, 24 kHz i16 → f32). Also add `capabilities()`, where the voices come from settings plus the 400-error voice list, and `speed: false`.
- [x] **M3.2** 🔎 Add `audio::playback`: a dedicated thread owns the `rodio` output and a `Sink`. It supports append clip / stop / clear and emits started/ended events.
- [x] **M3.3** Add `tutor::sentences::Splitter` to split the streaming token input into sentences. It handles abbreviations ("Mr.", "e.g."), decimals, "?!", and a max-length fallback. It is driven by `LanguagePack` rules and is unit-tested heavily.
- [x] **M3.4** Add the pipelined TTS worker: sentences → bounded mpsc → synthesize in order → append to the Sink. Audio starts after the first sentence. A `CancellationToken` stops everything.
- [x] **M3.5** Add the `stop_playback` command and a UI Stop button. Starting a new recording also stops playback.
- [x] **M3.6** Settings: TTS voice picker, plus a speed slider that is shown only when `capabilities().speed` is true (hidden for Phonon). Add an "auto-speak replies" toggle.

**Try it:** a full spoken loop. Speak, the tutor starts talking before its text finishes streaming, and Stop interrupts it right away.

## M4 — Corrections & progress tracking

- [x] **M4.1** 🔎 Define the analysis JSON schema: corrections[], topics[], vocabulary[], each correction with a `pattern_key`. Add `LlmProvider::chat_json` via Ollama `format: <JSON schema>`. Deserialize into Rust structs and validate (enums, non-empty, length caps), retrying once on invalid output.
- [x] **M4.2** Add the analysis prompt v1 (`prompts/analysis_v1.md`). It must avoid flagging correct sentences, normalize pattern keys against the existing keys we pass in, and use CEFR-appropriate explanations.
- [x] **M4.3** Add analysis persistence in one transaction: `corrections`, upsert `error_patterns` (occurrences, last_seen; keep the stored description, or the `LanguagePack` one for a starter key, rather than the model's wording), `topics` and `session_topics`, `vocabulary` (times_used/misused), and `messages.analysis_status`.
- [x] **M4.4** Run the analysis as a background task after each user turn (it never blocks the voice loop) and emit `analysis://ready`. On startup, re-run messages left `pending`.
- [x] **M4.5** Add a pattern status rule: `improving` when there are no occurrences in the last N user turns that touched the topic, and `mastered` after a longer streak. Keep it simple and configurable, with unit tests.
- [x] **M4.6** UI: a corrections panel beside the chat (per message: original → suggestion, explanation, kind badge).
- [x] **M4.7** UI: a Progress page with top recurring patterns, topics practiced, vocabulary learned, and sessions over time. Add the `get_progress_summary` command.
- [x] **M4.8** Add a session summary on `end_session` (LLM call) stored in `sessions.summary`.

**Try it:** make deliberate mistakes ("She don't like it", "I am agree"). Corrections appear beside the chat, and the Progress page shows the recurring patterns.

## M5 — Hands-free & polish

- [x] **M5.1** 🔎 Add Silero VAD via `ort` (model downloaded through the model manager, MIT). Use a streaming speech/silence state machine with configurable thresholds, and a `vad://state` event.
- [x] **M5.2** Add a hands-free mode toggle: the VAD ends the turn automatically, and push-to-talk is still available.
- [x] **M5.3** Barge-in: user speech detected during playback stops TTS and starts a new turn. Use a short hold-off and keep the mic open during playback. Echo is a risk, so recommend headphones and use a higher threshold during playback.
- [x] **M5.4** 🔎 Add a hardware check (`sysinfo`: RAM, chip, cores) that maps to presets: Light (base.en + small LLM), Balanced (small.en), Quality (larger Whisper + bigger LLM). Show it in the first-run wizard.
- [x] **M5.5** Model manager page: list installed and available models with size, license, delete, and disk usage.
- [x] **M5.6** Polish: error toasts, an Ollama-not-running banner with a retry button, and empty states.

**Try it:** turn on hands-free and have a conversation without touching anything. Talk over the tutor and it stops and listens.

## M6 — Spanish, Portuguese (Brazil) and Italian

Goal: a learner can practice several languages. Each language has its own section in the sidebar (flag + name + level), its own conversations, progress and vocabulary. Spanish ships end to end first (M6.1–M6.9); Portuguese and Italian are then mostly data (M6.10–M6.11).

Facts verified on 2026-12-01 (details and sources in ARCHITECTURE.md → "Languages"):
- The `phonon` tag we use is English-only (Apache-2.0). Its 40M tags cover es/pt/fr/de but are **CC BY-NC 4.0**, and **no Phonon model covers Italian**.
- Round trip on this Mac (Phonon → Whisper large-v3-turbo-q5_0): Phonon reads Spanish words clearly but with an English accent (Whisper auto-detects every clip as `en`). Portuguese comes out mediocre and Italian garbled ("insangnante", "TPS Redby Parler OG"), so Phonon is not usable as a model voice for a learner.
- macOS system voices (`say` / AVSpeechSynthesizer: Mónica es-ES, Paulina es-MX, Luciana pt-BR, Joana pt-PT, Alice it-IT, plus the Eddy/Flo/… families) round-trip almost perfectly (avg confidence 0.96–0.99, the right language auto-detected). `say --data-format=LEI16@24000 -o x.wav` takes about 0.4 s per sentence. They're OS components, so there is nothing to bundle and no GPL code.
- `ornith:9b` and `gemma4:12b-mlx` follow tutor prompt v1 in all three languages: short replies, an ending question, no corrections. There are occasional agreement slips (ornith wrote "Il mare e la pizza è").
- Whisper must keep the language **forced**. With auto-detect, accented speech is detected as English (seen in the round trip above).

- [x] **M6.1** Migration `0002_learner_languages.sql` (append-only): add `learner_languages(profile_id, target_lang, cefr_level, added_at, last_used_at, PK(profile_id, target_lang))`, seeded from the existing `learner_profile` row, plus the index `sessions(profile_id, target_lang, started_at DESC)`. `learner_profile.target_lang` now means "active language"; `learner_profile.cefr_level` is left as legacy (it can't be dropped in an append-only world) and is no longer read. Add a `db/learner_languages.rs` repo (list/add/update level/touch) with in-memory DB tests, including "the migration copies the English level". `get_profile` returns the active language's level in `cefrLevel`, so the UI is unchanged.
- [x] **M6.2** Scope sessions and progress by language. `start_session(target_lang)` (it must be one of the learner's languages), `list_sessions` returns `targetLang` per item, `get_progress_summary(target_lang)`, and `set_active_language(target_lang)` / `update_learner_language(target_lang, cefr_level)`. Prompts read the CEFR level from `learner_languages` for the **session's** language (the analysis worker and summary already use the session's language). `start_recording(session_id, …)` checks the Whisper model against the session's language, not the profile's. The UI passes the active language; there is still only English.
- [x] **M6.3** 🔎 Turn `LanguagePack` into the single source of per-language data. New fields: `whisper_lang` ("pt" for "pt-BR"), `prompt_name` ("Brazilian Portuguese"), `native_name` ("Português"), `flag` (an asset key), `tutor_notes` (variety/register line for the prompt), `preferred_tts` and `system_voice_locales`. Common pattern keys are split into `SHARED_PATTERNS` plus per-language ones. Add a `list_languages` command (the supported packs, for the UI). Fix the English-only spots found in the audit: Whisper gets `pack.whisper_lang` (it would reject "pt-BR"); `LearnerText::marked` trims `¿¡«»` as well as ASCII punctuation; the orchestrator's `unwrap_or(ENGLISH)` becomes an error. English output stays byte-identical (prompt snapshot test).
- [x] **M6.4** UI: language sections. Vendor the needed flag SVGs from `flag-icons` (MIT) as small React components (`src/components/flags/`), with a code badge ("ES") as the fallback. Sidebar: one collapsible section per learner language (flag, name, CEFR badge, "+" new chat), conversations grouped by `targetLang`, and the active section highlighted. Add a language dialog with a flag grid of supported packs plus a level picker. Progress and Models pages follow the active language (a flag tab strip on Progress). Remove hard-coded "English" from the copy ("Your English level", the "…or type in English" placeholder, the empty state).
- [x] **M6.5** Per-language speech recognition. `stt.modelByLang: { [lang]: modelId }` in settings, plus a `stt::resolve_model(settings, pack, installed)` resolver. The language's own pick comes first, then the global `whisperModel` if it supports the language, then the preset's multilingual model. `WhisperStt` takes the model per call and keeps **one** loaded context (it swaps on a change, so RAM stays flat). Presets gain `whisper_multilingual`: Light → `whisper-small`, Balanced and Quality → `whisper-large-v3-turbo-q5_0`. Settings → Speech shows the model per language. Unit tests for the resolver.
- [x] **M6.6** Per-language TTS routing. `TtsEngine` gains `languages()` (Phonon: `["en"]`) and `voices(lang)`; `TtsOptions` gains `lang`. `Engines.tts` becomes a `TtsRouter` that picks the engine per language from `tts.engineByLang` (default: `pack.preferred_tts`), with voices in `tts.voiceByLang`. `get_tts_info(lang)` and `preview_voice(lang, voice)` change to match. `StubTts` declares `["*"]`. Router unit tests: English → ollama, unknown language → a clear error.
- [x] **M6.7** 🔎 🙋 `SystemTts` (macOS): run `/usr/bin/say -v <voice> -r <wpm> --data-format=LEI16@24000 -o <tmp>.wav` in `spawn_blocking`, read it with `hound` → `AudioClip`, and delete the temp file. List voices with `say -v '?'` filtered by `pack.system_voice_locales`. `capabilities().speed = true`, mapped to a words-per-minute rate, so the speed slider appears for these voices. Text goes in as an argument after `--` (never through a shell). Not available on Windows yet: the router returns "no voice for this language" there, and replies are text-only. 🙋 For better voices: System Settings → Accessibility → Spoken Content → System voice → Manage Voices… → download an "Enhanced"/"Premium" voice for each language (e.g. Mónica/Paulina, Luciana, Alice).
- [x] **M6.8** Spanish pack (`es`). Abbreviations (`sr sra srta dr dra ud uds etc pág núm aprox av p.ej ee.uu`), voice sample, `tutor_notes` (the chosen variety, e.g. "Use neutral Latin American Spanish; use ustedes, not vosotros"), Spanish patterns (`ser_estar`, `por_para`, `preterite_imperfect`, `subjunctive`, `gender_agreement`, `number_agreement`, `personal_a`, `gustar_verbs`, `reflexive_verbs`, `object_pronouns`, `articles`, `verb_conjugation`), and a worked `analysis_example`. Explanation language: add an `analysis` settings section with `explanationLanguage: "auto" | "native" | "target"` (default `auto`). `auto` writes explanations and summaries in the native language at A1–A2 when it is known, and in the target language otherwise. `native` falls back to the target language when the native language is "und". Settings gets a matching "Explain corrections in" select. Unit tests cover all three modes × levels × unknown native language. Add `es` to `SUPPORTED`. Tests: the pack invariants, splitter cases with `¿…?`/`¡…!`/"Sra. López"/"3,5", and the rendered prompts for `es`.
- [x] **M6.9** Spanish quality pass. Ignored live tests (`YAPPA_TEST_MODEL=… cargo test live_es -- --ignored`) run five learner sentences with known mistakes through analysis and assert the expected pattern keys and no false positives on correct sentences. Tune the pack's example or notes if needed.

**Try it (Spanish):** add Spanish (B1) from the sidebar, start a chat under 🇪🇸, and say "Ayer yo ir al parque con mi amigos". You get a short Spanish reply in a Spanish system voice. Corrections flag `verb_tense`/`gender_agreement`-style keys, Progress under 🇪🇸 shows them, and the English section still has its old chats and progress.

- [x] **M6.10** Portuguese (Brazil) pack (`pt-BR`). Abbreviations (`sr sra srta dr dra prof profa etc pág núm av p.ex v.ex aprox obs`), `tutor_notes` ("Use Brazilian Portuguese: você, a gente is fine, colloquial but correct"), patterns (`ser_estar`, `preposition_contractions` (no/na/do/pelo), `preterite_imperfect`, `subjunctive` incl. future subjunctive, `personal_infinitive`, `gender_agreement`, `number_agreement`, `object_pronouns` (placement), `articles` (with possessives and names), `verb_prepositions` (gostar de, precisar de), `verb_conjugation`), an example, voices `pt-BR`. Tests like M6.8. `pt-PT` is **not** shipped (see D6).
- [x] **M6.11** Italian pack (`it`). Abbreviations (`sig sigg dott dr prof ing avv ecc pag p.es ca`), `tutor_notes`, patterns (`articles` (il/lo/l'/gli), `articulated_prepositions` (del/nello/sul), `auxiliary_essere_avere`, `passato_prossimo_imperfetto`, `past_participle_agreement`, `gender_agreement`, `number_agreement`, `subjunctive`, `ci_ne_pronouns`, `object_pronouns`, `reflexive_verbs`, `verb_conjugation`), an example, voices `it-IT`. Splitter tests with elisions ("l'amico. Poi…") and "Sig. Rossi".
- [x] **M6.12** First-run wizard: a new step 1 asks "What do you want to practice?" (a flag grid with multi-select, a level per language with an "I'm not sure" option that maps to A2, and the native language). The models step then shows, per chosen language, the speech model the preset picks and the voice status ("System voice: Luciana ✓", or how to install one). Existing installs never see the wizard; they use "Add a language".
- [x] **M6.13** Docs: README language table, ARCHITECTURE "Languages" section, the licensing watch-list, and a "how to add a language" checklist (a pack, tests, flag, voices).

**Try it:** add Portuguese and Italian next to English and Spanish. Each section keeps its own chats, level and progress. Every non-English tutor speaks with a native system voice, and switching sections while hands-free is on never mixes languages.

## M7 — Barge-in on laptop speakers (echo cancellation)

Goal: in hands-free mode on a MacBook's own speakers, the learner can talk over the tutor and it stops and listens, like with headphones. Today the mic is muted while the tutor talks there (`vad::ListenMode`, `devices::output_is_built_in_speakers`): the built-in mic hears the tutor as loudly as the learner, and Silero scores the tutor's clean speech above 0.85, so no threshold separates them. Echo cancellation (AEC) has to remove the tutor's own audio from the mic signal before voice detection sees it. Start after M6.6 is committed, so the commits stay apart.

Candidates (bindings checked on 2026-12-02):
- **A. macOS Voice Processing I/O**, the AEC FaceTime uses. `objc2-avf-audio` 0.3 has `AVAudioInputNode::setVoiceProcessingEnabled` and `setVoiceProcessingOtherAudioDuckingConfiguration`; `objc2-audio-toolbox` 0.3 has `kAudioUnitSubType_VoiceProcessingIO` and `kAUVoiceIOProperty_OtherAudioDuckingConfiguration`. It is tuned for this hardware, but the canceller needs the tutor's audio as its reference, so playback must go through the same `AVAudioEngine` instead of rodio while it's on.
- **B. Software AEC3 in pure Rust**: `sonora-aec3` (BSD-3, MIT-compatible) or `aec3`. Keeps cpal + rodio; we feed it the exact samples we play as the reference. Would also work on Windows. Risk: young ports, and laptop speakers distort in ways a reference-based canceller may not remove. (`webrtc-audio-processing` is skipped: it needs a C++ build.)

- [x] **M7.1** 🔎 Echo measurement harness: an ignored live test (`cargo test live_echo -- --ignored --nocapture`) that plays the voice sample through the speakers while recording, runs Silero over the mic audio, and prints the peak probability, the longest run ≥ `bargeInThreshold`, and how many `SpeechStart` events the barge-in rule would fire. Record a raw-mic baseline on MacBook speakers. Pass bar for AEC: no false starts over ~10 replies at normal volume, and real speech over the tutor detected within ~600 ms.
- [x] **M7.2** 🔎 🙋 Spike A and B against the harness. For each, also note the added latency, whether other apps' audio is ducked (e.g. Music), whether the tutor sounds quieter or worse, and what happens with a non-default mic picked in Settings. Pick one and record it as a decision in ARCHITECTURE.md. 🙋 Listen to both and say which sounds acceptable.
- [x] **M7.3** Echo-cancelled audio path (written for A; adjust if B wins). A macOS-only `audio/voice_io.rs` with one engine that owns mic and speaker, on its own thread and driven through a channel (the engine isn't `Send`, like cpal/rodio streams). `Playback` gains a second backend (rodio or voice I/O) behind the same `enqueue`/`stop`/`is_playing` and generation counters, so `Speaker` and everything above it are unchanged. Mic samples go through the existing capture `Sink` logic (level meter, VAD tap, gate, pre-roll), not a copy of it. Stub-backed unit tests for switching backends.
- [x] **M7.4** Wire it into hands-free. Start the engine when hands-free turns on with built-in speakers and the default or built-in mic; stop it when hands-free turns off or the chat closes (the same lifecycle as `MicHold` / `release_mic`). Push-to-talk and normal playback stay on rodio (full quality, no ducking). `ListenMode::new` takes `open_speakers && !echo_cancelled`. If the engine fails to start, log it and fall back to today's mute. Unit tests for the new `ListenMode` cases.
- [x] **M7.5** Tune with AEC on: `bargeInThreshold`/`bargeInMs`, `ECHO_TAIL`, and check that the 1 s pre-roll kept at a barge-in no longer contains the tutor's voice (the transcript doesn't start with its last words). Re-run the M7.1 harness and note the numbers in ARCHITECTURE.md.
- [x] **M7.6** UI and docs: the Settings barge-in copy and the chat's "Headphones work best" hint no longer say headphones are required on a Mac; ARCHITECTURE.md's barge-in section describes the echo-cancelled path and its fallback.

**Try it:** on MacBook speakers with no headphones, turn on hands-free, let the tutor talk, and say "wait, sorry" halfway through: it stops and answers you. Across ten replies where you stay quiet, it never interrupts itself.

## M8 — Google Cloud voices (first cloud provider)

Goal: native-sounding voices for every language, including Italian, from Google Cloud Text-to-Speech, as an opt-in engine next to Phonon and the system voices. Its free tier (about 1M characters a month for Chirp 3: HD voices) covers daily practice. Only the tutor's reply text leaves the machine, and only for languages where the learner picks this engine. Facts checked on 2026-12-02 (docs.cloud.google.com, REST v1):
- `POST https://texttospeech.googleapis.com/v1/text:synthesize` with `input.text` (≤ 5,000 bytes), `voice { languageCode, name }`, `audioConfig { audioEncoding, sampleRateHertz, speakingRate }`. `LINEAR16` comes back with a WAV header (base64 `audioContent`); `speakingRate` is 0.25–2.0, so `capabilities().speed = true`.
- `GET https://texttospeech.googleapis.com/v1/voices?languageCode=es` lists `voices[] { name, languageCodes, ssmlGender, naturalSampleRateHertz }`. Names are `<locale>-<model>-<voice>`, e.g. `pt-BR-Chirp3-HD-Achernar`. Chirp 3: HD covers en-US, es-US, es-ES, pt-BR and it-IT.
- Auth: an API key restricted to the Text-to-Speech API, sent as the `X-Goog-Api-Key` header (never in the URL).

- [x] **M8.1** `secrets.rs`: API keys in the OS keychain through `keyring` (v1 API: macOS Keychain, Windows Credential Manager). `get`/`set`/`delete` by provider id, service `dev.yappa.app`. Keys never go to the settings table, files, logs or the UI: commands report only whether a key is stored. Commands `cloud_key_status` and `set_cloud_key(provider, key | null)`.
- [x] **M8.2** `tts/google.rs` `GoogleTts`: `languages()` = every pack; `voices(lang)` lists Chirp 3: HD, then Neural2, WaveNet and Standard voices in the pack's preferred locales (`system_voice_locales` order), cached per language; `synthesize` asks for `LINEAR16` at 24 kHz and strips the WAV header with `hound`; speed maps to `speakingRate`. Reads the key from the keychain lazily, so the engine is always listed; without a key it says where to add one. Clear errors for a bad key, a disabled API and quota. Unit tests for parsing and voice ordering; an ignored live test with `YAPPA_GOOGLE_TTS_KEY`.
- [x] **M8.3** Settings: Models → "Google Cloud voices" with a key field (saved to the keychain, shown only as "Key saved · Remove"), a short privacy note and a link to the setup steps. Settings → Languages then offers "Google Cloud" per language. Never the default engine.
- [x] **M8.4** 🙋 Try it with a real key: one reply per language, compare against Phonon and the system voices, note latency and quality in ARCHITECTURE.md. README gets the setup steps.

**Try it:** add a Google Cloud API key in Settings → Models, pick "Google Cloud" for Italian under Languages, press ▶: a natural Italian voice. Remove the key and the engine says how to add it again.

## M9 — Tutor variety

Goal: conversations stop opening the same way.

- [x] **M9.1** Give each session an opening topic, derived from its id, in a section appended to the tutor prompt, and tell the model to skip stock openers.
- [x] **M9.2** Settings → General → "Tutor creativity" (1–5, default 3) maps to a tutor temperature of 0.5, 0.6, 0.7, 0.82 or 0.95 (`tutor.creativity`). Analysis and summaries keep their own fixed temperatures.

## M10 — Windows build and releases

Goal: anyone can download a macOS or Windows build from GitHub Releases.

- [x] **M10.1** Enable whisper-rs `metal` only on macOS, so whisper.cpp builds for the CPU on Windows.
- [x] **M10.2** CI workflow: frontend checks on Ubuntu; `cargo fmt`, `clippy -D warnings` and `cargo test` on macOS and Windows.
- [x] **M10.3** Release workflow: a `v*` tag builds the `.dmg` (ad-hoc signed) and the NSIS installer into a draft GitHub Release. README: install steps for unsigned builds, Windows build requirements, how to release.
- [ ] **M10.4** 🙋 Make the repo public, get CI green on Windows (fix whatever the `not(macos)` paths turn up), tag `v0.1.0`, and smoke-test both installers on real machines: Ollama, mic permission, Whisper download, keychain.

**Try it:** push `v0.1.0`; a draft release appears with a `.dmg` and a `-setup.exe` that install and hold a conversation.

## M11 — German

Goal: German (`de`) as a fifth practice language: standard German from Germany, du with the learner. Mostly data, plus two fixes for things only German does: dots after ordinals ("am 3. Oktober") and capitalized nouns.

- [x] **M11.1** German pack (`de`): abbreviations, `tutor_notes`, patterns (`verb_second`, `subordinate_word_order`, `preposition_case`, `accusative_dative`, `gender_agreement`, `adjective_endings`, `auxiliary_haben_sein`, `past_participle`, `separable_verbs`, `plural_forms`, `negation`, `reflexive_verbs`, `subjunctive`), an example, `de-DE` voices, the flag and prompt snapshots.
- [x] **M11.2** Sentence splitter: a new pack field `ordinal_dot` (a dot after a 1–2 digit number doesn't end a sentence), spaced abbreviations ("z. B."), and „…“ quotes.
- [x] **M11.3** New pack field `capitalized_nouns`: vocabulary lemmas and topics keep their case ("Haus", not "haus"). Other languages' prompts stay byte-identical.
- [x] **M11.4** Quality pass: `live_de_analysis` on gemma4:12b-mlx and ornith:9b; tune the pack and record the gaps.
- [x] **M11.5** 🙋 Voices: a Whisper round trip for the system voice and for `phonon:de` (CC BY-NC 4.0, opt-in only). Offer `phonon:de` only if it is clear. Both came back word for word (Anna 0.99, `phonon:de` 0.95).
- [x] **M11.6** Docs: README language table, ARCHITECTURE "Languages", the "How to add a language" checklist and the licensing watch-list.

**Try it:** add German (B1) and say "Morgen ich fahre mit den Bus nach Berlin". You get a short German reply in a German voice, corrections for word order and case, and "Bus" with a capital B on the Progress page.

## M12 — Translate tutor messages

Goal: a learner who doesn't understand the tutor can read the message, or one word of it, in their native language. It uses the conversation's own model, and translations are kept only while the app runs.

- [x] **M12.1** `tutor/translate.rs`, two prompts, and the commands `translate_message(message_id)` and `translate_word(message_id, start, end)`. A translation goes ahead of the correction analysis (`AnalysisWorker::run_first`), and a new turn drops it.
- [x] **M12.2** A language icon button beside each tutor bubble shows or hides the translation under the original text.
- [x] **M12.3** Click a word in a tutor message: a small popup shows its meaning in that sentence. Clicking elsewhere closes it.
- [x] **M12.4** Quality pass: `live_translate` on gemma4:12b-mlx and ornith:9b, then docs.

**Try it:** with Portuguese as your native language, chat in German. Click the icon beside a reply to read it in Portuguese, then click a word to see its meaning and click elsewhere to close it.

## M13 — Ollama on another computer

Goal: a learner who runs Ollama on a home server can point Yappa at it. `llm.ollamaUrl` already existed, with no UI.

- [x] **M13.1** Settings → Models → Advanced → "Ollama address": an IP or name with a port, or a full URL. `llm::ollama::normalize_url` validates and completes it on save, then the UI checks the connection. Errors for a remote address say what to check there. `NSLocalNetworkUsageDescription` for macOS's Local Network prompt.
- [ ] **M13.2** 🙋 Try it from a bundled build against Ollama on a second machine (`OLLAMA_HOST=0.0.0.0`): the macOS Local Network prompt, a spoken turn, then "Use this computer" to go back.

**Try it:** enter `192.168.1.50:11434` (your server's IP) and press Save. The tutor models listed are the server's. A wrong address shows what to check, and a bad one isn't saved.

## M14 — First-time tutorial

Goal: a new learner sees how to talk, replay, translate and read feedback before the first conversation. Skipping it by mistake is fine: Settings can show it again.

- [x] **M14.1** `setup.tutorialSeen` (default `false`, no migration): set when the tutorial is finished or skipped.
- [x] **M14.2** `Tutorial.tsx`: four slides with small examples. It opens after the setup wizard (finished or skipped), or at launch if it was never seen and there are no conversations.
- [x] **M14.3** Settings → General → "Show tutorial". While it's open, Space doesn't record and hands-free pauses.
- [x] **M14.4** `/showcase.html?screen=tutorial` and docs.

**Try it:** on a fresh install, skip setup and skip the tutorial. Restart: it stays closed. Open it again from Settings → General → Show tutorial.

## M15 — Interface in other languages

Goal: a learner can use Yappa in Brazilian Portuguese, not only English. The tutor, saved corrections and summaries don't change. Adding Spanish, Italian or German later means one message file plus catalog entries, with no component changes.

- [x] **M15.1** `ui.language` setting ("system", "en", "pt-BR"; no migration), the computer's language from Rust (`sys-locale`, `get_system_language`), and `src/i18n/` with one typed message file per language.
- [x] **M15.2** Setup, tutorial and Settings in both languages, with an "Interface language" picker in setup and Settings → General. Language names come from `Intl.DisplayNames`, and preset names and descriptions from the message files.
- [x] **M15.3** Every other screen, dates and numbers in the interface language, and an ESLint rule against text written directly in JSX.
- [x] **M15.4** Errors the learner can fix come from Rust as a code plus values (`AppError::User`), and the frontend writes the sentence.
- [ ] **M15.5** Model, preset and starter mistake descriptions from a per-language catalog (`src/i18n/catalog/`), checked by a Rust test.
- [ ] **M15.6** The macOS menu in the interface language, and translated permission prompts (`InfoPlist.strings`).
- [ ] **M15.7** `/showcase.html?lang=pt-BR` and docs.
- [ ] **M15.8** 🙋 Review the Portuguese texts, and try a bundled build on a Mac set to Portuguese.

**Try it:** Settings → General → Interface language → Português (Brasil). Everything switches at once, and stays after a restart.

## Later (not scheduled)

- Cloud providers: Ollama Cloud, OpenAI (key + Sign in with ChatGPT), Anthropic, with keys stored in the keychain via `keyring`.
- Windows support: TTS via sherpa-onnx (Kokoro/Piper). ⚠️ The espeak-ng GPL issue must be resolved first (see ARCHITECTURE.md). Windows `SystemTts` through WinRT `SpeechSynthesizer` (the `windows` crate, OS voices, no GPL) is the simpler path for es/pt/it.
- In-process `SystemTts` via `objc2-avf-audio` (`AVSpeechSynthesizer::writeUtterance_toBufferCallback`) to drop the 0.4 s `say` startup. Forum reports say the callback sometimes never fires, so it needs a spike first.
- `pt-PT` and `es-ES`/`es-MX` as separate packs; the interface in Spanish, Italian and German (M15 did English and Brazilian Portuguese).
- An open multilingual neural TTS once a license-clean option exists (Phonon 40M is CC BY-NC with no Italian; Supertonic 3 is OpenRAIL-M and its vendor is reportedly winding down).
- Barge-in on laptop speakers on Windows: the `Communications` audio category gives system AEC (or reuse the software AEC3 path if M7.2 picks it). macOS is M7.
- Ollama audio-input STT (your local `nemotron-3.5-bolt` advertises an `audio` capability).
- SRS review mode, scenario practice, and pronunciation feedback from `message_words`.
