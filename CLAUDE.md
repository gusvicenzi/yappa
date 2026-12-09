# CLAUDE.md — Yappa

Yappa is an open-source (MIT) Tauri 2 desktop app for practicing spoken conversation with an AI tutor. It runs 100% locally by default. English is the first target language, and the design is multi-language.

- **Plan:** `PLAN.md` (milestones M0–M5, checkable tasks).
- **Design:** `ARCHITECTURE.md` (modules, traits, data flow, events, schema).
- Update both files when a decision changes. Tick a task in PLAN.md in the same commit that completes it.

## The user

The user is a full-stack TypeScript/React/Node engineer who is **new to Rust**. When you make a Rust-specific choice (ownership, `Arc`, traits/`dyn`, `async-trait`, `Send`, lifetimes, error handling), explain it in 1–2 sentences, relating it to TS where that helps.

## Fixed decisions (do not change without asking)

- **Shell:** Tauri 2. macOS Apple Silicon first, then Windows; Linux is nice-to-have.
- **Package manager:** Yarn 4 via Corepack (`nodeLinker: node-modules`). Never use npm or pnpm.
- **Frontend:** React + TypeScript + Vite + Tailwind. No Next.js. Keep the UI simple.
- **Backend:** all heavy work runs in Rust (audio, STT, LLM/TTS calls, persistence). The frontend only renders and calls commands.
- **DB:** SQLite via `sqlx`. Use the runtime query API (`query_as` + `FromRow`), **not** the `query!` macros. Migrations go in `src-tauri/migrations/`, embedded via `sqlx::migrate!()`, and are append-only. sqlx 0.9 only accepts `&'static str` SQL (an injection guard), so write queries as literals with `?` binds, never with `format!`. The DB file is `<app_data_dir>/yappa.db`.
- **IDs and time:** IDs are TEXT UUIDv7. Timestamps are ISO-8601 UTC TEXT.
- **Pluggable engines:** the `LlmProvider`, `SttEngine`, and `TtsEngine` traits (`async-trait`, used as `Arc<dyn …>`) are chosen from settings.
  - MVP engines: `OllamaProvider` (localhost:11434 by default, address in Settings → Models → Advanced; streaming, `think: false`), `WhisperStt` (whisper-rs + Metal, word timestamps/confidence), and `OllamaTts` (`/v1/audio/speech`, model `phonon`).
  - Engine options are **capability-gated**. For example, Phonon has no speed control, so the UI hides the speed slider when `capabilities().speed == false`.
- **Secrets:** API keys go in the OS keychain via `keyring`, never in files or the settings table.
- **Models:** never bundle them. Download on demand into `<app_data_dir>/models/`, after showing the license and getting explicit acceptance. Verify the sha256.
- **License:** MIT. Never statically link GPL code (e.g. espeak-ng, which Piper/Kokoro phonemizers use). If a dependency forces this, stop and flag it.

## Tutor behavior (prompt v1, `src-tauri/prompts/tutor_system_v1.md`)

The tutor is a friendly, patient conversation partner that adapts to the learner's CEFR level. Replies are 1–3 sentences, natural, and always end with a question. They contain **no corrections**; corrections come from the separate M4 analysis call. Replies are **plain text with no markdown**, because they go to TTS.

## Commands

```bash
yarn install            # JS deps
yarn tauri dev          # run the app (dev)
yarn typecheck          # tsc --noEmit
yarn lint               # eslint (flat config, typescript-eslint + react-hooks)
yarn format             # prettier (format:check in CI)
. "$HOME/.cargo/env"    # if cargo isn't on PATH in a non-login shell
cd src-tauri && cargo fmt && cargo clippy --all-targets -- -D warnings
cd src-tauri && cargo test
yarn tauri build        # release bundle
```

## Working rules

1. **Check, don't guess.** Tauri 2, whisper-rs, cpal, rodio, sqlx, ort, and the Ollama speech API change often. Check current docs (Context7 or the web) before writing integration code.
2. **Vertical slices.** Every milestone ends runnable with `yarn tauri dev`. Prefer the simplest end-to-end path.
3. **Small commits:** one per PLAN.md task, with an imperative message (`M1.2: stream Ollama chat tokens`). Before each commit, run `cargo fmt`, `cargo clippy -D warnings`, and `yarn typecheck`, and they must all pass.
4. **When something only the user can do** comes up (install a tool, pull a model, grant a permission), give the exact command or step, then wait.
5. **Keep `commands/` thin.** Logic lives in `tutor/` and the engine modules, so it is testable without Tauri. Each engine has a `Stub*` implementation for tests.
6. **Streaming to the UI:** use `tauri::ipc::Channel<TurnEvent>` for per-request streams and `app.emit()` for global events (`models://progress`, `analysis://ready`, `audio://level`, `vad://state`). Hand-written TS mirrors of Rust IPC types live in `src/lib/ipc.ts`; keep them in sync.
7. **Dead code:** don't add crate-wide `#![allow(dead_code)]`. Engine modules that are defined ahead of use carry a labeled `#[allow(dead_code)]` in `lib.rs`; remove it when the engine is wired in.
8. **Threading:** `cpal` and `rodio` streams are not `Send`, so each lives on a dedicated thread controlled via channels. Whisper inference runs in `spawn_blocking`.
9. **Multi-language:** every learner-facing row has `target_lang`. Language-specific behavior goes in `tutor/language.rs` (`LanguagePack`), never hard-coded "English" in logic.
10. **Interface text** goes in `src/i18n/` (`en.tsx` defines the `Messages` type, `pt-BR.tsx` must match), read with `useMessages()` in components or `messages()` elsewhere. Never write text in JSX (`yarn lint` flags it). Errors the learner can fix are `UserError` variants in `error.rs`, sent as a code the UI translates in `errors.codes`. Text that comes from Rust (model descriptions, starter mistakes) gets an entry in `src/i18n/catalog/*.json`; a Rust test checks they are complete. The tutor's prompts and replies are not interface text.

## Layout

```
src/                 React app (components/, pages/, lib/ipc.ts)
src-tauri/src/       lib.rs, state.rs, settings.rs, error.rs,
                     commands/ llm/ stt/ tts/ audio/ tutor/ models/ db/
src-tauri/migrations/  src-tauri/prompts/
```
