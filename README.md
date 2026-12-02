# Yappa

Practice spoken conversation in a foreign language with a friendly AI tutor — 100% local by default.

You talk, Yappa transcribes (Whisper), a local LLM (Ollama) replies as a tutor, and the reply is spoken back. Corrections and progress (recurring mistakes, topics, vocabulary) are tracked over time.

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

Each language has its own conversations, level and progress. Pick them in the first-run wizard, or with **+ Add a language** in the sidebar.

**Better voices (macOS):** System Settings → Accessibility → Spoken Content → System voice → Manage Voices… and download an "Enhanced" or "Premium" voice for each language you practice. Yappa picks the best installed one; you can change it in Settings → Languages. On Windows, only English is spoken for now; other languages show replies as text.

**Google Cloud voices (optional, any OS):** natural voices for every language, including Italian. Only the tutor's replies in the languages you switch over are sent to Google; everything else stays local. The free tier covers about 1 million characters a month of Chirp 3 HD voices (check Google's pricing page for current numbers).

1. In the [Google Cloud console](https://console.cloud.google.com), create a project and turn on billing (needed even for the free tier).
2. **APIs & Services → Library**: enable **Cloud Text-to-Speech API**.
3. **APIs & Services → Credentials → Create credentials → API key**. Edit the key and, under **API restrictions**, allow only the Cloud Text-to-Speech API.
4. In Yappa: **Settings → Models → Google Cloud voices**, paste the key and Save. It's stored in your OS keychain (macOS may ask once to allow access).
5. **Settings → Languages**: pick a language, set the engine to **Google Cloud**, choose a voice (Chirp 3 HD voices are listed first) and press ▶.

Corrections are explained in the language you practice from B1 up, and in your native language at A1–A2. Change it in Settings → "Explain corrections in".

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

### Regenerating the screenshots

`/showcase.html` runs the real UI against fake data (`src/showcase/`), so it needs no Ollama, models or microphone. With `yarn dev` running, open <http://localhost:1420/showcase.html> (add `?screen=wizard` for the first-run setup). The images in `docs/screenshots/` were captured from it at 1280×800, 2× scale.

## License

MIT — see [LICENSE](LICENSE). Models are downloaded on demand and keep their own licenses.
