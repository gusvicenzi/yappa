import { useCallback, useEffect, useState } from "react";
import {
  api,
  CEFR_LEVELS,
  errorMessage,
  type AppInfo,
  type CefrLevel,
  type ExplanationLanguage,
  type ModelInfo,
  type Profile,
  type Settings,
} from "../lib/ipc";
import { CEFR_DESCRIPTIONS, NATIVE_LANGUAGES } from "../lib/languages";
import { LanguageSpeechModels } from "./LanguageSpeechModels";
import { MicrophoneSettings } from "./MicrophoneSettings";
import { SpeechModelPicker } from "./SpeechModelPicker";
import { VoiceSettings } from "./VoiceSettings";

interface Props {
  settings: Settings;
  profile: Profile;
  /** The active language's name, for "Your Spanish level". */
  languageName: string | null;
  onSettingsChange: (s: Settings) => void;
  onProfileChange: (p: Profile) => void;
  onClose: () => void;
}

export function SettingsDialog({
  settings,
  profile,
  languageName,
  onSettingsChange,
  onProfileChange,
  onClose,
}: Props) {
  const [models, setModels] = useState<ModelInfo[] | null>(null);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);

  const fetchModels = useCallback(() => {
    return api
      .listLlmModels()
      .then((m) => {
        setModels(m);
        setModelsError(null);
      })
      .catch((e: unknown) => {
        setModels(null);
        setModelsError(errorMessage(e));
      });
  }, []);

  const loadModels = useCallback(() => {
    setModels(null); // show "Loading…" while refreshing
    setModelsError(null);
    void fetchModels();
  }, [fetchModels]);

  useEffect(() => {
    void fetchModels();
    api
      .getAppInfo()
      .then(setInfo)
      .catch(() => {});
  }, [fetchModels]);

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  async function saveModel(model: string) {
    setSaveError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, llm: { ...settings.llm, model } }));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveStt(stt: Settings["stt"]) {
    setSaveError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, stt }));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveVad(vad: Settings["vad"]) {
    setSaveError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, vad }));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveAudio(audio: Settings["audio"]) {
    setSaveError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, audio }));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveExplanationLanguage(explanationLanguage: ExplanationLanguage) {
    setSaveError(null);
    try {
      onSettingsChange(
        await api.updateSettings({ ...settings, analysis: { explanationLanguage } }),
      );
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveTts(tts: Settings["tts"]) {
    setSaveError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, tts }));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveProfile(nativeLang: string, cefrLevel: CefrLevel) {
    setSaveError(null);
    try {
      onProfileChange(await api.updateProfile(nativeLang, cefrLevel));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  return (
    <div
      className="fixed inset-0 z-10 flex items-center justify-center bg-slate-900/30 p-4"
      onClick={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-title"
        className="max-h-[90vh] w-full max-w-xl space-y-6 overflow-x-hidden overflow-y-auto rounded-xl bg-white p-6 shadow-xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between">
          <h2 id="settings-title" className="text-lg font-semibold">
            Settings
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-md px-2 py-1 text-sm text-slate-600 hover:bg-slate-100"
          >
            Close
          </button>
        </div>

        <section className="space-y-2">
          <div className="flex items-center justify-between">
            <label htmlFor="model" className="text-sm font-medium">
              Tutor model (Ollama)
            </label>
            <button
              type="button"
              onClick={loadModels}
              className="text-xs text-indigo-600 hover:underline"
            >
              Refresh
            </button>
          </div>
          {modelsError ? (
            <p className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800">
              {modelsError}
            </p>
          ) : models === null ? (
            <p className="text-sm text-slate-500">Loading models…</p>
          ) : models.length === 0 ? (
            <p className="text-sm text-slate-600">
              No chat models found. Pull one first, for example{" "}
              <code className="rounded bg-slate-100 px-1">ollama pull gemma3:4b</code>.
            </p>
          ) : (
            <select
              id="model"
              value={settings.llm.model ?? ""}
              onChange={(e) => void saveModel(e.target.value)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
            >
              <option value="" disabled>
                Choose a model…
              </option>
              {models.map((m) => (
                <option key={m.name} value={m.name}>
                  {m.name}
                  {m.parameterSize ? ` (${m.parameterSize})` : ""}
                </option>
              ))}
              {settings.llm.model && !models.some((m) => m.name === settings.llm.model) && (
                <option value={settings.llm.model}>{settings.llm.model} (not installed)</option>
              )}
            </select>
          )}
          <p className="text-xs text-slate-500">
            Smaller models reply faster. New conversations use the selected model.
          </p>
        </section>

        <section>
          <MicrophoneSettings settings={settings} onSave={saveAudio} />
        </section>

        <section className="space-y-2">
          <h3 className="text-sm font-medium">Speech recognition (Whisper)</h3>
          <LanguageSpeechModels settings={settings} onSave={(stt) => void saveStt(stt)} />
          <h4 className="pt-2 text-xs font-medium text-slate-600">Default model</h4>
          <p className="text-xs text-slate-500">
            Used for every language it understands that is set to Automatic. English-only models are
            more accurate in English.
          </p>
          <SpeechModelPicker
            selected={settings.stt.whisperModel}
            onSelect={(id) => void saveStt({ ...settings.stt, whisperModel: id })}
          />
        </section>

        <section className="space-y-2">
          <h3 className="text-sm font-medium">Voice detection</h3>
          <p className="text-xs text-slate-500">
            Notices when you start and stop talking. Needed for hands-free mode.
          </p>
          <SpeechModelPicker kind="vad" selected="silero-vad" onSelect={() => {}} />
          <label className="flex items-start gap-2 pt-1 text-sm">
            <input
              type="checkbox"
              checked={settings.vad.bargeIn}
              onChange={(e) => void saveVad({ ...settings.vad, bargeIn: e.target.checked })}
              className="mt-0.5 accent-indigo-600"
            />
            <span>
              Let me interrupt the tutor (hands-free)
              <span className="block text-xs text-slate-500">
                Start talking while the tutor speaks and it stops to listen. On a Mac&apos;s
                built-in speakers, Yappa cancels the tutor&apos;s echo so the mic hears only you
                (this needs the system&apos;s default mic, and other apps&apos; sound gets a little
                quieter while hands-free is on). With other speakers, headphones work best: turn
                this off if the tutor cuts itself off.
              </span>
            </span>
          </label>
        </section>

        <section className="space-y-2">
          <h3 className="text-sm font-medium">Tutor voice</h3>
          <VoiceSettings settings={settings} onSave={saveTts} />
        </section>

        <section className="grid grid-cols-2 gap-4">
          <div className="space-y-2">
            <label htmlFor="cefr" className="text-sm font-medium">
              {languageName ? `Your ${languageName} level` : "Your level"}
            </label>
            <select
              id="cefr"
              value={profile.cefrLevel}
              onChange={(e) => void saveProfile(profile.nativeLang, e.target.value as CefrLevel)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
            >
              {CEFR_LEVELS.map((l) => (
                <option key={l} value={l}>
                  {CEFR_DESCRIPTIONS[l]}
                </option>
              ))}
            </select>
          </div>
          <div className="space-y-2">
            <label htmlFor="native" className="text-sm font-medium">
              Your native language
            </label>
            <select
              id="native"
              value={profile.nativeLang}
              onChange={(e) => void saveProfile(e.target.value, profile.cefrLevel)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
            >
              {NATIVE_LANGUAGES.map((l) => (
                <option key={l.code} value={l.code}>
                  {l.name}
                </option>
              ))}
            </select>
          </div>
        </section>

        <section className="space-y-2">
          <label htmlFor="explain" className="text-sm font-medium">
            Explain corrections in
          </label>
          <select
            id="explain"
            value={settings.analysis.explanationLanguage}
            onChange={(e) => void saveExplanationLanguage(e.target.value as ExplanationLanguage)}
            className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
          >
            <option value="auto">Automatic: my language at A1–A2, then the one I practice</option>
            <option value="native">My native language</option>
            <option value="target">The language I&apos;m practicing</option>
          </select>
          <p className="text-xs text-slate-500">
            Also used for the summary at the end of a conversation.
            {profile.nativeLang === "und" &&
              " Pick your native language above, or explanations stay in the language you practice."}
          </p>
        </section>

        {saveError && <p className="text-sm text-red-700">{saveError}</p>}

        {info && (
          <footer className="border-t border-slate-100 pt-4 text-xs text-slate-500">
            Yappa {info.version} · data in{" "}
            <span className="font-mono break-all">{info.dataDir}</span>
          </footer>
        )}
      </div>
    </div>
  );
}
