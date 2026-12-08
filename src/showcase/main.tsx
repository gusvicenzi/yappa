// Dev-only: runs the real UI against fake data so README screenshots don't
// need Ollama, Whisper or a microphone. Open `/showcase.html` with `yarn dev`
// (`?screen=wizard` for the first-run wizard, `?screen=tutorial` for the
// tutorial). Not part of the app bundle.
import { mockIPC } from "@tauri-apps/api/mocks";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "../App";
import "../index.css";
import { handle } from "./mock";

const screen = new URLSearchParams(location.search).get("screen");
mockIPC((cmd, args) => handle(cmd, (args ?? {}) as Record<string, unknown>, screen), {
  shouldMockEvents: true,
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
