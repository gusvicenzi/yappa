// Typed wrappers around Tauri commands.
// Keep these types in sync with the Rust structs (serde camelCase).

import { Channel, invoke } from "@tauri-apps/api/core";
import { languageName, messages, type UiLanguage, type UiLanguagePref } from "../i18n";

/**
 * A problem the learner can fix (Rust `error::UserError`). The UI writes the
 * sentence from `code` and `params` in the interface language; language
 * params are codes ("pt-BR").
 */
export type UserError =
  | { code: "ollamaNotRunning"; params: { url: string } }
  | { code: "ollamaUnreachable"; params: { url: string; localNetwork: boolean } }
  | {
      code: "ollamaAddress";
      params: { problem: "format" | "scheme" | "credentials" | "query" | "port" };
    }
  | { code: "noTutorModel" }
  | { code: "emptyReply" }
  | { code: "speechModelMissing"; params: { language: string; model: string } }
  | { code: "speechModelNotDownloaded"; params: { model: string } }
  | { code: "vadModelMissing" }
  | { code: "voiceEngineUnavailable"; params: { language: string; engine: string } }
  | { code: "voiceEngineOtherLanguages"; params: { language: string; engine: string } }
  | { code: "phononModelMissing"; params: { model: string; nonCommercial: boolean } }
  | { code: "googleKeyMissing" }
  | { code: "googleKeyRejected" }
  | { code: "googleApiDisabled" }
  | { code: "googleQuota" }
  | { code: "googleOffline" }
  | { code: "googleNoVoice"; params: { language: string } }
  | { code: "microphoneNotFound" }
  | { code: "microphoneFailed"; params: { detail: string } }
  | { code: "downloadFailed"; params: { detail: string } }
  | { code: "downloadCorrupted" }
  | { code: "translationNeedsNativeLanguage" }
  | { code: "translationTimeout" }
  | { code: "translationFailed" };

/** `params` of the `UserError` with `code`, or `{}` for one without. */
export type UserErrorParams<C extends UserError["code"]> =
  Extract<UserError, { code: C }> extends { params: infer P } ? P : Record<string, never>;

/**
 * Error shape for every rejected command (Rust `ErrorPayload`), also sent in
 * `LlmStatus.error`, `TtsInfo.error` and `tts://error`. `message` is English.
 */
export type AppError = {
  kind: "io" | "json" | "tauri" | "db" | "not_found" | "invalid" | "engine";
  message: string;
} & (UserError | { code?: undefined });

export function isAppError(e: unknown): e is AppError {
  return typeof e === "object" && e !== null && "kind" in e && "message" in e;
}

/** What went wrong, in the interface language when Rust sent a `code`. */
export function errorMessage(e: unknown): string {
  const m = messages().errors;
  if (isAppError(e)) {
    if (e.code && e.code in m.codes) {
      const params: Record<string, unknown> = { ...("params" in e ? e.params : {}) };
      if (typeof params.language === "string") {
        params.language = languageName(params.language) ?? params.language;
      }
      const write = m.codes[e.code] as (p: Record<string, unknown>) => string;
      return write(params);
    }
    return m.other(e.message);
  }
  if (e instanceof Error) return m.other(e.message);
  return m.other(String(e));
}

export interface EngineIds {
  llm: string;
  stt: string;
  tts: string;
}

export const CEFR_LEVELS = ["A1", "A2", "B1", "B2", "C1", "C2"] as const;
export type CefrLevel = (typeof CEFR_LEVELS)[number];

export interface Profile {
  id: string;
  displayName: string;
  nativeLang: string;
  targetLang: string;
  cefrLevel: CefrLevel;
  createdAt: string;
}

/** Rust `db::learner_languages::LearnerLanguage`: one language the learner studies. */
export interface LearnerLanguage {
  profileId: string;
  targetLang: string;
  cefrLevel: CefrLevel;
  addedAt: string;
  lastUsedAt: string | null;
}

/** Rust `commands::profile::LanguageChoice`: one language picked in the wizard. */
export interface LanguageChoice {
  targetLang: string;
  cefrLevel: CefrLevel;
}

/** Rust `tutor::language::LanguageInfo`: a target language Yappa supports. */
export interface SupportedLanguage {
  /** BCP-47 code, the `targetLang` everywhere else ("en", "pt-BR"). */
  code: string;
  /** English name ("Portuguese"). */
  name: string;
  /** The language's name for itself ("Português"). */
  nativeName: string;
  /** Flag asset key, an ISO 3166 country code ("br"). */
  flag: string;
}

export interface AppInfo {
  version: string;
  dataDir: string;
  dbPath: string;
  engines: EngineIds;
  profile: Profile;
}

/** Mirrors `llm::ollama::DEFAULT_URL`. */
export const DEFAULT_OLLAMA_URL = "http://localhost:11434";

export interface Settings {
  engines: EngineIds;
  /** `ollamaUrl`: the Ollama server's base URL. `updateSettings` also takes a
   *  bare "host:port" and returns the full URL. */
  llm: { model: string | null; ollamaUrl: string };
  stt: {
    /** Default model, for every language it handles without a pick of its own. */
    whisperModel: string;
    /** The learner's model per target language (`{ es: "whisper-small" }`). */
    modelByLang: Record<string, string>;
  };
  tts: {
    ollamaModel: string;
    /** Voice engine per language; unset = the language's preferred engine. */
    engineByLang: Record<string, string>;
    /** Voice per language; unset = the engine's default voice. */
    voiceByLang: Record<string, string>;
    /** Only used by engines that support speed (`TtsInfo.speed`). */
    speed: number;
    autoSpeak: boolean;
  };
  /** Rust `PatternRule`: clean turns before a pattern is improving/mastered. */
  patterns: { improvingAfter: number; masteredAfter: number; minWords: number };
  /** Rust `vad::VadSettings` (voice activity detection, M5). */
  vad: VadSettings;
  /** First-run wizard (M5.4) and tutorial (M14). */
  setup: { completed: boolean; preset: PresetId | null; tutorialSeen: boolean };
  /** Microphone (`InputDevice.id`); null = system default. */
  audio: { inputDevice: string | null };
  analysis: { explanationLanguage: ExplanationLanguage };
  /** Rust `TutorSettings`. `creativity` is 1 (predictable) to 5 (creative). */
  tutor: { creativity: number };
  /** Rust `UiSettings` (M15): "system" follows the computer's language. */
  ui: { language: UiLanguagePref };
}

/**
 * Language of correction explanations and session summaries (Rust
 * `tutor::prompt::ExplanationLanguage`). `auto`: the native language at
 * A1–A2 when it's known, the language being practiced from B1 up.
 */
export type ExplanationLanguage = "auto" | "native" | "target";

/** Rust `audio::devices::InputDevice`. */
export interface InputDevice {
  id: string;
  name: string;
  /** Known on macOS only. Hands-free keeps a Bluetooth mic open. */
  bluetooth: boolean;
  isDefault: boolean;
}

export interface VadSettings {
  /** Probability (0..1) at which speech may start. */
  startThreshold: number;
  /** Probability under which a frame counts as silence while speaking. */
  endThreshold: number;
  minSpeechMs: number;
  /** Silence this long ends the utterance. */
  endSilenceMs: number;
  /** An utterance ends after this long even without a pause (noise). */
  maxSpeechMs: number;
  /** Listen continuously; the turn ends when the learner stops talking. */
  handsFree: boolean;
  /** Hands-free: talking over the tutor stops it and starts a new turn. */
  bargeIn: boolean;
  /** Stricter start probability while the tutor speaks (echo). */
  bargeInThreshold: number;
  /** Hold-off: speech must last this long over the tutor. */
  bargeInMs: number;
}

/** Payload of the global `vad://state` event. */
export interface VadState {
  speaking: boolean;
  /** The learner started over the tutor, whose voice was stopped. */
  bargeIn: boolean;
}

/** Rust `hardware::PresetId`. */
export type PresetId = "light" | "balanced" | "quality";

/** Rust `hardware::HardwareInfo`. */
export interface HardwareInfo {
  chip: string;
  arch: string;
  totalMemoryBytes: number;
  physicalCores: number | null;
  logicalCores: number;
  /** Whisper can use the GPU (Apple Silicon). */
  gpuSpeech: boolean;
}

/** Rust `hardware::PresetOption` (a `Preset` plus the best installed LLM). */
export interface PresetOption {
  id: PresetId;
  name: string;
  description: string;
  whisperModel: string;
  /** Multilingual Whisper model for languages `whisperModel` can't handle. */
  whisperMultilingual: string;
  /** Largest tutor model, in billions of parameters. */
  llmMaxBillions: number;
  suggestedLlm: string | null;
}

/** Rust `hardware::HardwareCheck`. */
export interface HardwareCheck {
  hardware: HardwareInfo;
  recommended: PresetId;
  presets: PresetOption[];
  /** Set when Ollama couldn't list models. */
  llmError: string | null;
}

export interface ModelInfo {
  name: string;
  sizeBytes: number | null;
  family: string | null;
  parameterSize: string | null;
}

/** Is the active LLM provider answering? (Rust `llm::LlmStatus`, M5.6) */
export interface LlmStatus {
  provider: string;
  reachable: boolean;
  /** Chat models the provider offers (0 when unreachable). */
  modelCount: number;
  /** Why it's unreachable; show it with `errorMessage`. */
  error: AppError | null;
}

export interface Session {
  id: string;
  profileId: string;
  targetLang: string;
  scenario: string | null;
  llmProvider: string;
  llmModel: string;
  startedAt: string;
  endedAt: string | null;
  summary: string | null;
  /** Hidden from the sidebar's main list; still counts toward progress. */
  archivedAt: string | null;
}

export interface SessionListItem {
  id: string;
  /** The session's language (fixed for its lifetime). */
  targetLang: string;
  startedAt: string;
  endedAt: string | null;
  llmModel: string;
  messageCount: number;
  firstUserText: string | null;
  /** End-of-session summary; null until the background worker writes it. */
  summary: string | null;
  archivedAt: string | null;
}

export type Role = "user" | "tutor" | "system";

/** Rust `db::messages::AnalysisStatus`. User messages start as "pending". */
export type AnalysisStatus = "none" | "pending" | "done" | "failed";

export interface Message {
  id: string;
  sessionId: string;
  seq: number;
  role: Role;
  text: string;
  audioPath: string | null;
  sttEngine: string | null;
  sttAvgConfidence: number | null;
  latencyMs: number | null;
  analysisStatus: AnalysisStatus;
  createdAt: string;
}

/** A word recognized by speech-to-text (Rust `stt::Word`). */
export interface Word {
  text: string;
  startMs: number;
  endMs: number;
  /** 0..1 */
  confidence: number;
}

/** A saved STT word (Rust `MessageWord`). */
export interface MessageWord {
  messageId: string;
  idx: number;
  word: string;
  startMs: number;
  endMs: number;
  confidence: number;
}

/** Streamed during a turn (Rust `TurnEvent`). */
export type TurnEvent =
  | { type: "transcribing" }
  | { type: "nothingHeard" }
  | { type: "userMessage"; message: Message; words: Word[] }
  | { type: "tutorDelta"; text: string }
  | { type: "turnDone"; message: Message };

export interface ModelLicense {
  id: string;
  name: string;
  url: string;
  summary: string;
}

export type ModelKind = "stt" | "vad";

export interface ModelStatus {
  id: string;
  kind: ModelKind;
  name: string;
  description: string;
  languages: string[];
  fileName: string;
  sizeBytes: number;
  sha256: string;
  license: ModelLicense;
  installed: boolean;
  /** ISO time of the download, when installed. */
  installedAt: string | null;
}

/** Rust `models::ModelsOverview` (model manager page, M5.5). */
export interface ModelsOverview {
  models: ModelStatus[];
  /** Bytes under the models folder, including unfinished downloads. */
  diskBytes: number;
  modelsDir: string;
}

/** Rust `stt::ModelSource`: why a language uses its speech model. */
export type SpeechModelSource = "language" | "global" | "preset" | "installed";

/** Rust `commands::models::LanguageSpeechModel` (`stt::resolve_model`). */
export interface LanguageSpeechModel {
  targetLang: string;
  modelId: string;
  name: string;
  source: SpeechModelSource;
  installed: boolean;
}

export interface Voice {
  id: string;
  name: string;
}

/** Rust `secrets::PROVIDERS`: cloud services that take an API key. */
export type CloudProvider = "google-tts";

/** Rust `commands::secrets::CloudKeyStatus`. The key itself never leaves Rust. */
export interface CloudKeyStatus {
  provider: CloudProvider;
  saved: boolean;
}

/** A voice engine that can speak a language (Rust `TtsEngineOption`). */
export interface TtsEngineOption {
  id: string;
  name: string;
  /** How it differs for this language, e.g. "European Portuguese accent". */
  accentNote: string | null;
}

/** Voice options for one language (Rust `TtsInfo`). */
export interface TtsInfo {
  /** The engine this language uses; it may be unavailable (see `error`). */
  engine: string;
  /** Engines that can speak this language on this computer. */
  engines: TtsEngineOption[];
  /** Show the speed slider only when true. */
  speed: boolean;
  voices: Voice[];
  /** Why there's no voice (no engine for the language, the model isn't
   *  pulled); show it with `errorMessage`. */
  error: AppError | null;
}

/** Payload of the global `models://progress` event. */
export interface DownloadProgress {
  id: string;
  downloaded: number;
  total: number;
}

/** Rust `db::analysis::CorrectionRow`. */
export interface Correction {
  id: string;
  messageId: string;
  kind: "grammar" | "vocabulary" | "naturalness" | "pronunciation";
  original: string;
  suggestion: string;
  explanation: string;
  /** 1 = minor, 2 = clear error, 3 = meaning unclear. */
  severity: number;
  patternKey: string | null;
  createdAt: string;
}

/** Rust `tutor::patterns::PatternStatus`. */
export type PatternStatus = "active" | "improving" | "mastered";

/** Rust `db::progress::ProgressSummary` and its parts. */
export interface ProgressSummary {
  totals: {
    sessions: number;
    messages: number;
    corrections: number;
    words: number;
    patternsMastered: number;
  };
  /** Most frequent first. */
  patterns: {
    key: string;
    description: string;
    occurrences: number;
    status: PatternStatus;
    lastSeen: string;
  }[];
  topics: { name: string; category: string | null; sessions: number; mentions: number }[];
  /** Newest first. */
  recentWords: { lemma: string; timesUsed: number; timesMisused: number }[];
  /** Last 30 days, oldest first; group by local day in the UI. */
  recentSessions: { startedAt: string; messages: number }[];
}

/** Payload of the global `session://summary` event (Rust `SummaryReady`). */
export interface SummaryReady {
  sessionId: string;
  summary: string;
}

/** Payload of the global `analysis://ready` event (Rust `AnalysisReady`). */
export interface AnalysisReady {
  messageId: string;
  sessionId: string;
  status: Extract<AnalysisStatus, "done" | "failed">;
}

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  /** The computer's language, as far as the interface is translated. */
  getSystemLanguage: () => invoke<UiLanguage>("get_system_language"),
  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
  listLlmModels: () => invoke<ModelInfo[]>("list_llm_models"),
  checkLlm: () => invoke<LlmStatus>("check_llm"),
  runHardwareCheck: () => invoke<HardwareCheck>("run_hardware_check"),

  listModels: () => invoke<ModelStatus[]>("list_models"),
  getModelsOverview: () => invoke<ModelsOverview>("get_models_overview"),
  downloadModel: (id: string, acceptLicense: boolean) =>
    invoke<void>("download_model", { id, acceptLicense }),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  /** The speech model each of the learner's languages uses. */
  listSpeechModelsByLang: () => invoke<LanguageSpeechModel[]>("list_speech_models_by_lang"),

  /** Whether each cloud provider has an API key in the keychain (M8). */
  cloudKeyStatus: () => invoke<CloudKeyStatus[]>("cloud_key_status"),
  /** Save a provider's API key in the keychain, or remove it with `null`. */
  setCloudKey: (provider: CloudProvider, key: string | null) =>
    invoke<void>("set_cloud_key", { provider, key }),

  /** Target languages Yappa supports (not the learner's own languages). */
  listLanguages: () => invoke<SupportedLanguage[]>("list_languages"),
  getProfile: () => invoke<Profile>("get_profile"),
  updateProfile: (nativeLang: string, cefrLevel: CefrLevel) =>
    invoke<Profile>("update_profile", { nativeLang, cefrLevel }),
  /** Make one of the learner's languages the active one. */
  setActiveLanguage: (targetLang: string) => invoke<Profile>("set_active_language", { targetLang }),
  /** The learner's languages with their levels, oldest first. */
  listLearnerLanguages: () => invoke<LearnerLanguage[]>("list_learner_languages"),
  /** Start learning a supported language. Doesn't make it active. */
  addLearnerLanguage: (targetLang: string, cefrLevel: CefrLevel) =>
    invoke<LearnerLanguage>("add_learner_language", { targetLang, cefrLevel }),
  /**
   * First-run wizard: set the native language and the languages to practice
   * (the first becomes active). Unchosen languages without chats are removed.
   */
  setUpLanguages: (nativeLang: string, languages: LanguageChoice[]) =>
    invoke<Profile>("set_up_languages", { nativeLang, languages }),
  updateLearnerLanguage: (targetLang: string, cefrLevel: CefrLevel) =>
    invoke<LearnerLanguage>("update_learner_language", { targetLang, cefrLevel }),

  /** `targetLang` must be one of the learner's languages. */
  startSession: (targetLang: string) => invoke<Session>("start_session", { targetLang }),
  endSession: (sessionId: string) => invoke<Session>("end_session", { sessionId }),
  /** Archiving also ends the session; continuing it later unarchives it. */
  archiveSession: (sessionId: string, archived: boolean) =>
    invoke<Session>("archive_session", { sessionId, archived }),
  /** Deletes the conversation and its messages and corrections for good. */
  deleteSession: (sessionId: string) => invoke<void>("delete_session", { sessionId }),
  listSessions: () => invoke<SessionListItem[]>("list_sessions"),
  getSessionMessages: (sessionId: string) =>
    invoke<Message[]>("get_session_messages", { sessionId }),

  getSessionWords: (sessionId: string) => invoke<MessageWord[]>("get_session_words", { sessionId }),
  getSessionCorrections: (sessionId: string) =>
    invoke<Correction[]>("get_session_corrections", { sessionId }),
  getProgressSummary: (targetLang: string) =>
    invoke<ProgressSummary>("get_progress_summary", { targetLang }),

  getTtsInfo: (lang: string) => invoke<TtsInfo>("get_tts_info", { lang }),
  stopPlayback: () => invoke<void>("stop_playback"),
  /** Say `lang`'s sample sentence in `voice` (null = engine default). */
  previewVoice: (lang: string, voice: string | null) =>
    invoke<void>("preview_voice", { lang, voice }),
  /** Say a tutor message again; `slow` = 0.75× speed, same pitch. Stops anything playing. */
  replayMessage: (messageId: string, slow: boolean) =>
    invoke<void>("replay_message", { messageId, slow }),
  /**
   * A tutor message in the learner's native language. Null when a turn
   * started meanwhile: the tutor's reply gets the model first.
   */
  translateMessage: (messageId: string) =>
    invoke<string | null>("translate_message", { messageId }),
  /** What the word at `start..end` (string offsets) means in that message. */
  translateWord: (messageId: string, start: number, end: number) =>
    invoke<string | null>("translate_word", { messageId, start, end }),

  /**
   * The speech model is checked against the session's language.
   * Hands-free: the mic waits for speech, and `vad://state` reports when it ends.
   */
  startRecording: (sessionId: string, handsFree = false) =>
    invoke<void>("start_recording", { sessionId, handsFree }),
  cancelRecording: () => invoke<void>("cancel_recording"),
  /** Hands-free off: let a Bluetooth mic held open between turns go. */
  releaseMic: () => invoke<void>("release_mic"),
  listInputDevices: () => invoke<InputDevice[]>("list_input_devices"),
  /** Resolves with the tutor reply, or null if no speech was recognized. */
  stopRecording: (sessionId: string, onEvent: (e: TurnEvent) => void) => {
    const channel = new Channel<TurnEvent>();
    channel.onmessage = onEvent;
    return invoke<Message | null>("stop_recording", { sessionId, onEvent: channel });
  },

  /** Resolves with the saved tutor message once the reply is complete. */
  sendTextMessage: (sessionId: string, text: string, onEvent: (e: TurnEvent) => void) => {
    const channel = new Channel<TurnEvent>();
    channel.onmessage = onEvent;
    return invoke<Message>("send_text_message", { sessionId, text, onEvent: channel });
  },
};
