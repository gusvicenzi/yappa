import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  api,
  CEFR_LEVELS,
  DEFAULT_OLLAMA_URL,
  errorMessage,
  type AppInfo,
  type CefrLevel,
  type ExplanationLanguage,
  type ModelInfo,
  type Profile,
  type Settings,
} from "../lib/ipc";
import { useMessages, type UiLanguagePref } from "../i18n";
import { nativeLanguageOptions } from "../lib/languages";
import { Flag } from "./flags/Flag";
import { CloudVoicesSettings } from "./CloudVoicesSettings";
import { LanguageSpeechModels } from "./LanguageSpeechModels";
import { InterfaceLanguagePicker } from "./InterfaceLanguagePicker";
import { MicrophoneSettings } from "./MicrophoneSettings";
import { OllamaAddressSettings } from "./OllamaAddressSettings";
import type { SidebarLanguage } from "./Sidebar";
import { SpeechModelPicker } from "./SpeechModelPicker";
import { VoiceSettings } from "./VoiceSettings";

interface Props {
  /** The tab to open on. */
  initialTab: SettingsTab;
  settings: Settings;
  profile: Profile;
  /** The learner's languages, for the Languages tab. */
  languages: SidebarLanguage[];
  onSettingsChange: (s: Settings) => void;
  /** Yappa now talks to another Ollama server: check that it answers. */
  onLlmAddressChange: () => void;
  onProfileChange: (p: Profile) => void;
  /** A language's level changed: reload the languages and the profile. */
  onLevelChange: () => void;
  /** Close Settings and open the tutorial. */
  onShowTutorial: () => void;
  /** A conversation turn is running (the tutorial would cover it). */
  busy: boolean;
  onClose: () => void;
}

export type SettingsTab = "general" | "models" | "languages";
const TABS: SettingsTab[] = ["general", "models", "languages"];

/**
 * Settings in three tabs: General (you and the app), Models (the engines and
 * defaults), and Languages (level, voice and speech model per language). The
 * Languages tab opens on the active language but never depends on it.
 */

export function SettingsDialog({
  initialTab,
  settings,
  profile,
  languages,
  onSettingsChange,
  onLlmAddressChange,
  onProfileChange,
  onLevelChange,
  onShowTutorial,
  busy,
  onClose,
}: Props) {
  const m = useMessages();
  const t = m.settings;
  const [tab, setTab] = useState(initialTab);
  const [langCode, setLangCode] = useState(profile.targetLang);
  const lang = languages.find((l) => l.targetLang === langCode) ?? languages[0] ?? null;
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

  async function saveTutor(tutor: Settings["tutor"]) {
    setSaveError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, tutor }));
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

  async function saveInterfaceLanguage(language: UiLanguagePref) {
    setSaveError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, ui: { language } }));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveNativeLanguage(nativeLang: string) {
    setSaveError(null);
    try {
      onProfileChange(await api.updateProfile(nativeLang, profile.cefrLevel));
    } catch (e) {
      setSaveError(errorMessage(e));
    }
  }

  async function saveLevel(targetLang: string, cefrLevel: CefrLevel) {
    setSaveError(null);
    try {
      await api.updateLearnerLanguage(targetLang, cefrLevel);
      onLevelChange();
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
        className="flex h-[min(90vh,720px)] w-full max-w-xl flex-col overflow-hidden rounded-xl bg-white shadow-xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between px-6 pt-5">
          <h2 id="settings-title" className="text-lg font-semibold">
            {t.title}
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-md px-2 py-1 text-sm text-slate-600 hover:bg-slate-100"
          >
            {m.common.close}
          </button>
        </div>

        <div role="tablist" className="flex gap-1 border-b border-slate-200 px-6 pt-3">
          {TABS.map((id) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              onClick={() => setTab(id)}
              className={`-mb-px border-b-2 px-3 py-2 text-sm font-medium ${
                tab === id
                  ? "border-indigo-600 text-indigo-700"
                  : "border-transparent text-slate-600 hover:text-slate-900"
              }`}
            >
              {t.tabs[id]}
            </button>
          ))}
        </div>

        <div
          role="tabpanel"
          className="min-h-0 flex-1 space-y-6 overflow-x-hidden overflow-y-auto p-6"
        >
          {tab === "general" && (
            <>
              <section>
                <InterfaceLanguagePicker
                  value={settings.ui.language}
                  onChange={(l) => void saveInterfaceLanguage(l)}
                />
              </section>

              <section className="space-y-2">
                <label htmlFor="native" className="text-sm font-medium">
                  {t.nativeLanguage}
                </label>
                <select
                  id="native"
                  value={profile.nativeLang}
                  onChange={(e) => void saveNativeLanguage(e.target.value)}
                  className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                >
                  {nativeLanguageOptions(m.common.preferNotToSay).map((l) => (
                    <option key={l.code} value={l.code}>
                      {l.name}
                    </option>
                  ))}
                </select>
              </section>

              <section className="space-y-2">
                <label htmlFor="explain" className="text-sm font-medium">
                  {t.explainIn}
                </label>
                <select
                  id="explain"
                  value={settings.analysis.explanationLanguage}
                  onChange={(e) =>
                    void saveExplanationLanguage(e.target.value as ExplanationLanguage)
                  }
                  className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                >
                  <option value="auto">{t.explainAuto}</option>
                  <option value="native">{t.explainNative}</option>
                  <option value="target">{t.explainTarget}</option>
                </select>
                <p className="text-xs text-slate-500">
                  {t.explainHint}
                  {profile.nativeLang === "und" && t.explainNoNative}
                </p>
              </section>

              <section>
                <MicrophoneSettings settings={settings} onSave={saveAudio} />
              </section>

              <section className="space-y-3">
                <h3 className="text-sm font-medium">{t.talking}</h3>
                <div className="space-y-2">
                  <label htmlFor="creativity" className="block text-sm">
                    {t.creativity}
                  </label>
                  <select
                    id="creativity"
                    value={settings.tutor.creativity}
                    onChange={(e) => void saveTutor({ creativity: Number(e.target.value) })}
                    className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                  >
                    {t.creativityLevels.map((label, i) => (
                      <option key={i} value={i + 1}>
                        {label}
                      </option>
                    ))}
                  </select>
                  <p className="text-xs text-slate-500">{t.creativityHint}</p>
                </div>
                <label className="flex items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={settings.tts.autoSpeak}
                    onChange={(e) => void saveTts({ ...settings.tts, autoSpeak: e.target.checked })}
                    className="accent-indigo-600"
                  />
                  {t.autoSpeak}
                </label>
                <label className="flex items-start gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={settings.vad.bargeIn}
                    onChange={(e) => void saveVad({ ...settings.vad, bargeIn: e.target.checked })}
                    className="mt-0.5 accent-indigo-600"
                  />
                  <span>
                    {t.bargeIn}
                    <span className="block text-xs text-slate-500">{t.bargeInHint}</span>
                  </span>
                </label>
              </section>

              <section className="flex items-center justify-between gap-4">
                <div>
                  <h3 className="text-sm font-medium">{t.tutorial}</h3>
                  <p className="text-xs text-slate-500">{t.tutorialHint}</p>
                </div>
                <button
                  type="button"
                  onClick={onShowTutorial}
                  disabled={busy}
                  className="shrink-0 rounded-md border border-slate-300 px-3 py-1.5 text-sm hover:bg-slate-50 disabled:opacity-50"
                >
                  {t.showTutorial}
                </button>
              </section>
            </>
          )}

          {tab === "models" && (
            <>
              <section className="space-y-2">
                <div className="flex items-center justify-between">
                  <label htmlFor="model" className="text-sm font-medium">
                    {t.tutorModel}
                  </label>
                  <button
                    type="button"
                    onClick={loadModels}
                    className="text-xs text-indigo-600 hover:underline"
                  >
                    {m.common.refresh}
                  </button>
                </div>
                {modelsError ? (
                  <p className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800">
                    {modelsError}
                  </p>
                ) : models === null ? (
                  <p className="text-sm text-slate-500">{t.loadingModels}</p>
                ) : models.length === 0 ? (
                  <p className="text-sm text-slate-600">
                    {t.noChatModels(
                      <code className="rounded bg-slate-100 px-1">{"ollama pull gemma3:4b"}</code>,
                    )}
                  </p>
                ) : (
                  <select
                    id="model"
                    value={settings.llm.model ?? ""}
                    onChange={(e) => void saveModel(e.target.value)}
                    className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                  >
                    <option value="" disabled>
                      {t.chooseModel}
                    </option>
                    {models.map((model) => (
                      <option key={model.name} value={model.name}>
                        {model.name}
                        {model.parameterSize ? ` (${model.parameterSize})` : ""}
                      </option>
                    ))}
                    {settings.llm.model &&
                      !models.some((model) => model.name === settings.llm.model) && (
                        <option value={settings.llm.model}>
                          {t.notInstalled(settings.llm.model)}
                        </option>
                      )}
                  </select>
                )}
                <p className="text-xs text-slate-500">{t.modelHint}</p>
              </section>

              <section className="space-y-2">
                <h3 className="text-sm font-medium">{t.whisper}</h3>
                <p className="text-xs text-slate-500">{t.whisperHint}</p>
                <SpeechModelPicker
                  selected={settings.stt.whisperModel}
                  onSelect={(id) => void saveStt({ ...settings.stt, whisperModel: id })}
                />
              </section>

              <section className="space-y-2">
                <h3 className="text-sm font-medium">{t.vad}</h3>
                <p className="text-xs text-slate-500">{t.vadHint}</p>
                <SpeechModelPicker kind="vad" selected="silero-vad" onSelect={() => {}} />
              </section>

              <section>
                <CloudVoicesSettings />
              </section>

              {/* Starts open when a custom address is in use, so it's easy to find. */}
              <AdvancedSection startOpen={settings.llm.ollamaUrl !== DEFAULT_OLLAMA_URL}>
                <OllamaAddressSettings
                  settings={settings}
                  onSaved={(s) => {
                    onSettingsChange(s);
                    onLlmAddressChange();
                    loadModels();
                  }}
                />
              </AdvancedSection>
            </>
          )}

          {tab === "languages" &&
            (lang === null ? (
              <p className="text-sm text-slate-500">{t.addLanguageFirst}</p>
            ) : (
              <>
                <div className="flex flex-wrap gap-2">
                  {languages.map((l) => (
                    <button
                      key={l.targetLang}
                      type="button"
                      aria-pressed={l.targetLang === lang.targetLang}
                      onClick={() => setLangCode(l.targetLang)}
                      className={`flex items-center gap-2 rounded-full border px-3 py-1 text-sm ${
                        l.targetLang === lang.targetLang
                          ? "border-indigo-300 bg-indigo-50 text-indigo-700"
                          : "border-slate-200 text-slate-700 hover:bg-slate-50"
                      }`}
                    >
                      <Flag flag={l.view.flag} code={l.view.code} />
                      {l.view.name}
                      <span className="text-xs text-slate-500">{l.cefrLevel}</span>
                    </button>
                  ))}
                </div>

                <section className="space-y-2">
                  <label htmlFor="cefr" className="text-sm font-medium">
                    {t.level(lang.view.inSentence)}
                  </label>
                  <select
                    id="cefr"
                    value={lang.cefrLevel}
                    onChange={(e) => void saveLevel(lang.targetLang, e.target.value as CefrLevel)}
                    className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                  >
                    {CEFR_LEVELS.map((l) => (
                      <option key={l} value={l}>
                        {m.common.levels[l]}
                      </option>
                    ))}
                  </select>
                  <p className="text-xs text-slate-500">{t.levelHint}</p>
                </section>

                <section className="space-y-2">
                  <h3 className="text-sm font-medium">{t.tutorVoice}</h3>
                  <VoiceSettings
                    key={lang.targetLang}
                    settings={settings}
                    onSave={saveTts}
                    only={lang.targetLang}
                  />
                </section>

                <section className="space-y-2">
                  <h3 className="text-sm font-medium">{t.speechRecognition}</h3>
                  <LanguageSpeechModels
                    key={lang.targetLang}
                    settings={settings}
                    onSave={(stt) => void saveStt(stt)}
                    only={lang.targetLang}
                  />
                </section>
              </>
            ))}

          {saveError && <p className="text-sm text-red-700">{saveError}</p>}
        </div>

        {info && (
          <footer className="border-t border-slate-100 px-6 py-3 text-xs text-slate-500">
            {t.footer(info.version, <span className="font-mono break-all">{info.dataDir}</span>)}
          </footer>
        )}
      </div>
    </div>
  );
}

/** Collapsed settings most learners never need. */
function AdvancedSection({ startOpen, children }: { startOpen: boolean; children: ReactNode }) {
  const t = useMessages().settings;
  const [open, setOpen] = useState(startOpen);
  return (
    <details
      open={open}
      onToggle={(e) => setOpen(e.currentTarget.open)}
      className="border-t border-slate-200 pt-4"
    >
      <summary className="cursor-pointer text-sm font-medium">{t.advanced}</summary>
      <div className="mt-3">{children}</div>
    </details>
  );
}
