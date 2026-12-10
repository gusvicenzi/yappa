# Yappa

Practice spoken conversation in a foreign language with a friendly AI tutor — 100% local by default.

You talk, Yappa transcribes (Whisper), a local LLM (Ollama) replies as a tutor, and the reply is spoken back. Corrections and progress (recurring mistakes, topics, vocabulary) are tracked over time.

Didn't understand the tutor? Translate a whole message into your native language with the button beside it, or click a single word.

> Status: early development. See [PLAN.md](PLAN.md) and [ARCHITECTURE.md](ARCHITECTURE.md).

## Screenshots

Sample data: a Brazilian learner practicing English, Spanish and Italian.

![A conversation with the tutor, with corrections on the right](docs/screenshots/chat.png)

*Talk (or type) and the tutor answers in 1–3 sentences. Corrections appear beside the chat, and words Whisper wasn't sure about are underlined.*

| | |
|---|---|
| ![A finished conversation with its summary](docs/screenshots/summary.png) | ![Progress: practice chart, recurring mistakes, topics and words](docs/screenshots/progress.png) |
| **Summaries** — each conversation ends with a short recap and next steps. | **Progress** — recurring mistakes move from practicing to improving to mastered. |
| ![Settings → Languages: level, tutor voice and speech model per language](docs/screenshots/settings.png) | ![Models: downloaded speech models, disk use and Ollama tutor models](docs/screenshots/models.png) |
| **Settings** — level, voice and speech model for each language. | **Models** — downloaded on demand, with the license shown first. |
| ![First-run setup: choose languages](docs/screenshots/setup-languages.png) | ![First-run setup: choose models](docs/screenshots/setup-models.png) |
| **Setup** — pick your languages… | **Setup** — …and a hardware-matched set of models. |

## Languages

| Language | Code | Tutor voice | Speech recognition | Notes |
|---|---|---|---|---|
| 🇬🇧 English | `en` | Phonon via Ollama (`ollama pull phonon`), or a macOS voice | any Whisper model (`.en` models too) | |
| 🇪🇸 Spanish | `es` | macOS voice (Paulina, Mónica…), or Phonon (`ollama pull phonon:es`, non-commercial license) | multilingual Whisper (small or larger) | Neutral Latin American Spanish (tú, ustedes) |
| 🇧🇷 Portuguese (Brazil) | `pt-BR` | macOS voice (Luciana…), or Phonon with a European Portuguese accent (`ollama pull phonon:pt`, non-commercial license) | multilingual Whisper (small or larger) | você, a gente; European Portuguese isn't offered yet |
| 🇮🇹 Italian | `it` | macOS voice (Alice…) | multilingual Whisper (small or larger) | Works best with a 12B+ tutor model (e.g. gemma4:12b) |
| 🇩🇪 German | `de` | macOS voice (Anna…), or Phonon (`ollama pull phonon:de`, non-commercial license) | multilingual Whisper (small or larger) | Standard German with du. Works best with a 12B+ tutor model (e.g. gemma4:12b) |

Each language has its own conversations, level and progress. Pick them in the first-run wizard, or with **+ Add a language** in the sidebar.

**Interface language:** Yappa's own screens are in English or Brazilian Portuguese. It follows your computer's language until you pick one in setup or in **Settings → General → Interface language**. This is separate from your native language, which decides how corrections and translations are explained.

After setup, a short tutorial shows how to talk, replay, translate and read your feedback. See it again in **Settings → General → Show tutorial**.

**Better voices (macOS):** System Settings → Accessibility → Spoken Content → System voice → Manage Voices… and download an "Enhanced" or "Premium" voice for each language you practice. Yappa picks the best installed one; you can change it in Settings → Languages. On Windows, only English is spoken for now; other languages show replies as text.

**Google Cloud voices (optional, any OS):** natural voices for every language, including Italian. Only the tutor's replies in the languages you switch over are sent to Google; everything else stays local. The free tier covers about 1 million characters a month of Chirp 3 HD voices (check Google's pricing page for current numbers).

1. In the [Google Cloud console](https://console.cloud.google.com), create a project and turn on billing (needed even for the free tier).
2. **APIs & Services → Library**: enable **Cloud Text-to-Speech API**.
3. **APIs & Services → Credentials → Create credentials → API key**. Edit the key and, under **API restrictions**, allow only the Cloud Text-to-Speech API.
4. In Yappa: **Settings → Models → Google Cloud voices**, paste the key and Save. It's stored in your OS keychain (macOS may ask once to allow access).
5. **Settings → Languages**: pick a language, set the engine to **Google Cloud**, choose a voice (Chirp 3 HD voices are listed first) and press ▶.

Corrections are explained in the language you practice from B1 up, and in your native language at A1–A2. Change it in Settings → "Explain corrections in".

## Install

Download the installer for your system from [Releases](https://github.com/gusvicenzi/yappa/releases): `.dmg` for macOS (Apple Silicon), `-setup.exe` for Windows (x64). You also need [Ollama](https://ollama.com), on the same computer or [on another one](#ollama-on-another-computer).

The builds aren't signed with a paid certificate yet, so the OS warns the first time you open them:

- **macOS:** open the app once, dismiss the warning, then go to System Settings → Privacy & Security and click **Open Anyway**.
- **Windows:** on the SmartScreen dialog click **More info → Run anyway**. Windows asks for microphone access the first time; if it doesn't, check Settings → Privacy & security → Microphone.

On Windows, Whisper runs on the CPU (pick a smaller speech model), and only English replies are spoken unless you add Google Cloud voices; other languages show replies as text.

### Ollama on another computer

1. On that computer, start Ollama with `OLLAMA_HOST=0.0.0.0` so it accepts connections from your network.
2. In Yappa, open Settings → Models → Advanced and enter its IP and port, for example `192.168.1.50:11434`. A full URL such as `https://ollama.example.com` works too.
3. On macOS, allow Yappa to find devices on your local network when asked (later: System Settings → Privacy & Security → Local Network).

Your conversations are then sent to that computer, unencrypted over plain `http`. Ollama has no password, so do this only on a network you trust. Whisper still runs on your own computer.

## Requirements (macOS, Apple Silicon)

- Rust (stable) — https://rustup.rs
- Node 20+ with Corepack enabled (`corepack enable`) — the repo pins Yarn 4
- CMake (`brew install cmake`) — builds whisper.cpp
- [Ollama](https://ollama.com) running locally

## Development

```bash
yarn install
yarn tauri dev
```

### Building on Windows

Visual Studio Build Tools ("Desktop development with C++"), Rust (stable, MSVC), Node 24 with Corepack, CMake, and [LLVM](https://github.com/llvm/llvm-project/releases) (whisper-rs needs `libclang`; set `LIBCLANG_PATH` if it isn't found). Then `yarn install` and `yarn tauri build`.

## Releases

CI (`.github/workflows/ci.yml`) runs the frontend checks plus `cargo fmt`, `clippy` and `test` on macOS and Windows for pushes to `main` and pull requests. To release, bump `version` in `src-tauri/tauri.conf.json` and `package.json`, then push a matching tag:

```bash
git tag v0.1.0 && git push origin v0.1.0
```

`.github/workflows/release.yml` builds the macOS `.dmg` and the Windows installer into a draft GitHub Release; check it, then publish.

### Regenerating the screenshots

`/showcase.html` runs the real UI against fake data (`src/showcase/`), so it needs no Ollama, models or microphone. With `yarn dev` running, open <http://localhost:1420/showcase.html> (add `?screen=wizard` for the first-run setup, or `?screen=tutorial` for the tutorial, and `lang=pt-BR` for the interface in Portuguese, e.g. `?screen=wizard&lang=pt-BR`). The images in `docs/screenshots/` were captured from it at 1280×800, 2× scale.

### Translating the interface

Interface text lives in `src/i18n/`, never in components (`yarn lint` flags text written directly in JSX). To add a language, for example Spanish:

1. Copy `src/i18n/pt-BR.tsx` to `es.tsx` and translate it. It is typed as `Messages`, so `yarn typecheck` lists anything missing.
2. Copy `src/i18n/catalog/pt-BR.json` to `es.json` (model descriptions, license summaries, starter mistakes), import it in `src/i18n/catalog.ts`, and add it to the `catalogs` list of the `every_catalog_has_every_rust_text` test in `src-tauri/src/locale.rs`.
3. Add the language to `UiLanguage`, `UI_LANGUAGES` and `resolveUiLanguage` in `src/i18n/index.ts`, to `UiLanguage`, `UiLanguagePref` and `from_locales` in Rust (`locale.rs`, `settings.rs`), and the menu labels in `menu.rs`.
4. Add `src-tauri/locales/es.lproj/InfoPlist.strings` (the macOS permission prompts), list it under `bundle.macOS.files` in `tauri.conf.json`, and add `es` to `CFBundleLocalizations` in `Info.plist`.
5. Check every screen in `/showcase.html?lang=es`, at the window's minimum size too.

## License

MIT — see [LICENSE](LICENSE). Models are downloaded on demand and keep their own licenses.
