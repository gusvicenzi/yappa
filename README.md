# Yappa

Practice spoken conversation in a foreign language with a friendly AI tutor — 100% local by default.

You talk, Yappa transcribes (Whisper), a local LLM (Ollama) replies as a tutor, and the reply is spoken back. Corrections and progress (recurring mistakes, topics, vocabulary) are tracked over time.

> Status: early development. See [PLAN.md](PLAN.md) and [ARCHITECTURE.md](ARCHITECTURE.md).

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
