// Typed wrappers around Tauri commands.
// Keep these types in sync with the Rust structs (serde camelCase).

import { invoke } from "@tauri-apps/api/core";

/** Error shape for every rejected command (Rust `AppError`). */
export interface AppError {
  kind: "io" | "json" | "tauri" | "db" | "not_found" | "invalid" | "engine";
  message: string;
}

export function isAppError(e: unknown): e is AppError {
  return typeof e === "object" && e !== null && "kind" in e && "message" in e;
}

export function errorMessage(e: unknown): string {
  if (isAppError(e)) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}

export interface EngineIds {
  llm: string;
  stt: string;
  tts: string;
}

export type CefrLevel = "A1" | "A2" | "B1" | "B2" | "C1" | "C2";

export interface Profile {
  id: string;
  displayName: string;
  nativeLang: string;
  targetLang: string;
  cefrLevel: CefrLevel;
  createdAt: string;
}

export interface AppInfo {
  version: string;
  dataDir: string;
  dbPath: string;
  engines: EngineIds;
  profile: Profile;
}

export interface Settings {
  engines: EngineIds;
  llm: { model: string | null; ollamaUrl: string };
  stt: { whisperModel: string };
  tts: { voice: string | null; speed: number; autoSpeak: boolean };
}

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
};
