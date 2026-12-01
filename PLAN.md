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
- [ ] **M4.7** UI: a Progress page with top recurring patterns, topics practiced, vocabulary learned, and sessions over time. Add the `get_progress_summary` command.
- [ ] **M4.8** Add a session summary on `end_session` (LLM call) stored in `sessions.summary`.

**Try it:** make deliberate mistakes ("She don't like it", "I am agree"). Corrections appear beside the chat, and the Progress page shows the recurring patterns.

## M5 — Hands-free & polish

- [ ] **M5.1** 🔎 Add Silero VAD via `ort` (model downloaded through the model manager, MIT). Use a streaming speech/silence state machine with configurable thresholds, and a `vad://state` event.
- [ ] **M5.2** Add a hands-free mode toggle: the VAD ends the turn automatically, and push-to-talk is still available.
- [ ] **M5.3** Barge-in: user speech detected during playback stops TTS and starts a new turn. Use a short hold-off and keep the mic open during playback. Echo is a risk, so recommend headphones and use a higher threshold during playback.
- [ ] **M5.4** 🔎 Add a hardware check (`sysinfo`: RAM, chip, cores) that maps to presets: Light (base.en + small LLM), Balanced (small.en), Quality (larger Whisper + bigger LLM). Show it in the first-run wizard.
- [ ] **M5.5** Model manager page: list installed and available models with size, license, delete, and disk usage.
- [ ] **M5.6** Polish: error toasts, an Ollama-not-running banner with a retry button, and empty states.

**Try it:** turn on hands-free and have a conversation without touching anything. Talk over the tutor and it stops and listens.

## Later (not scheduled)

- Cloud providers: Ollama Cloud, OpenAI (key + Sign in with ChatGPT), Anthropic, with keys stored in the keychain via `keyring`.
- Windows support: TTS via sherpa-onnx (Kokoro/Piper). ⚠️ The espeak-ng GPL issue must be resolved first (see ARCHITECTURE.md).
- More languages via `LanguagePack`.
- Ollama audio-input STT (your local `nemotron-3.5-bolt` advertises an `audio` capability).
- SRS review mode, scenario practice, and pronunciation feedback from `message_words`.
