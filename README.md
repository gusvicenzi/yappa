# Yappa

Practice spoken conversation in a foreign language with a friendly AI tutor — 100% local by default.

You talk, Yappa transcribes (Whisper), a local LLM (Ollama) replies as a tutor, and the reply is spoken back. Corrections and progress (recurring mistakes, topics, vocabulary) are tracked over time.

> Status: early development. See [PLAN.md](PLAN.md) and [ARCHITECTURE.md](ARCHITECTURE.md).

## Languages

| Language | Code | Tutor voice | Speech recognition | Notes |
|---|---|---|---|---|
| 🇬🇧 English | `en` | Phonon via Ollama (`ollama pull phonon`), or a macOS voice | any Whisper model (`.en` models too) | |
| 🇪🇸 Spanish | `es` | macOS voice (Paulina, Mónica…), or Phonon (`ollama pull phonon:es`, non-commercial license) | multilingual Whisper (small or larger) | Neutral Latin American Spanish (tú, ustedes) |
| 🇧🇷 Portuguese (Brazil) | `pt-BR` | macOS voice (Luciana…), or Phonon with a European Portuguese accent (`ollama pull phonon:pt`, non-commercial license) | multilingual Whisper (small or larger) | você, a gente; European Portuguese isn't offered yet |
| 🇮🇹 Italian | `it` | macOS voice (Alice…) | multilingual Whisper (small or larger) | Works best with a 12B+ tutor model (e.g. gemma4:12b) |

Each language has its own conversations, level and progress. Pick them in the first-run wizard, or with **+ Add a language** in the sidebar.

**Better voices (macOS):** System Settings → Accessibility → Spoken Content → System voice → Manage Voices… and download an "Enhanced" or "Premium" voice for each language you practice. Yappa picks the best installed one; you can change it in Settings → Tutor voice. On Windows, only English is spoken for now; other languages show replies as text.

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

## License

MIT — see [LICENSE](LICENSE). Models are downloaded on demand and keep their own licenses.
