import { useCallback, useEffect, useState } from "react";
import {
  api,
  CEFR_LEVELS,
  errorMessage,
  type CefrLevel,
  type HardwareCheck,
  type LanguageChoice,
  type ModelInfo,
  type ModelStatus,
  type PresetId,
  type PresetOption,
  type Profile,
  type Settings,
  type SupportedLanguage,
  type TtsInfo,
} from "../lib/ipc";
import { useMessages, type UiLanguagePref } from "../i18n";
import { languageView, nativeLanguageOptions, supportsLanguage } from "../lib/languages";
import { InterfaceLanguagePicker } from "./InterfaceLanguagePicker";
import { Flag } from "./flags/Flag";
import { SpeechModelPicker } from "./SpeechModelPicker";

interface Props {
  settings: Settings;
  profile: Profile | null;
  /** Target languages Yappa supports (`list_languages`). */
  supported: SupportedLanguage[];
  /**
   * Called when the wizard is finished or skipped, with the saved settings
   * and, when the language step was saved, the updated profile.
   */
  onDone: (s: Settings, p: Profile | null) => void;
  /** Saved before the wizard ends (the interface language). */
  onSettingsChange: (s: Settings) => void;
}

/** "I'm not sure" in the level picker; saved as A2. */
const UNSURE = "unsure";
const UNSURE_LEVEL: CefrLevel = "A2";
type LevelPick = CefrLevel | typeof UNSURE;

type Step = 1 | 2 | 3;

/**
 * First run: the languages to practice, a hardware check with a preset, then
 * the tutor and speech models, with what each chosen language will use.
 */
export function SetupWizard({ settings, profile, supported, onDone, onSettingsChange }: Props) {
  const m = useMessages();
  const t = m.wizard;
  const [check, setCheck] = useState<HardwareCheck | null>(null);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [step, setStep] = useState<Step>(1);
  const [picked, setPicked] = useState<{ code: string; level: LevelPick }[]>([]);
  const [nativeLang, setNativeLang] = useState(profile?.nativeLang ?? "und");
  const [presetId, setPresetId] = useState<PresetId | null>(null);
  const [llm, setLlm] = useState<string | null>(settings.llm.model);
  const [whisper, setWhisper] = useState(settings.stt.whisperModel);
  const [saving, setSaving] = useState(false);

  const runCheck = useCallback(
    () =>
      api
        .runHardwareCheck()
        .then(async (c) => {
          // The full list, for learners who want a model outside the budget.
          const all = c.llmError ? [] : await api.listLlmModels().catch(() => []);
          setCheck(c);
          setModels(all);
          setError(null);
          return c;
        })
        .catch((e: unknown) => {
          setError(errorMessage(e));
          return null;
        }),
    [],
  );

  function choose(p: PresetOption) {
    setPresetId(p.id);
    setWhisper(p.whisperModel);
    setLlm((current) => p.suggestedLlm ?? current);
  }

  useEffect(() => {
    void runCheck().then((c) => {
      const p = c?.presets.find((x) => x.id === c.recommended);
      if (p) choose(p);
    });
  }, [runCheck]);

  // Retry after starting Ollama or pulling a model: refresh the suggestion.
  async function retry() {
    const c = await runCheck();
    const p = c?.presets.find((x) => x.id === presetId);
    if (p?.suggestedLlm) setLlm((current) => current ?? p.suggestedLlm);
  }

  function toggle(code: string) {
    setPicked((list) =>
      list.some((l) => l.code === code)
        ? list.filter((l) => l.code !== code)
        : [...list, { code, level: UNSURE }],
    );
  }

  function setLevel(code: string, level: LevelPick) {
    setPicked((list) => list.map((l) => (l.code === code ? { ...l, level } : l)));
  }

  async function saveInterfaceLanguage(language: UiLanguagePref) {
    setError(null);
    try {
      onSettingsChange(await api.updateSettings({ ...settings, ui: { language } }));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function finish(skip: boolean) {
    setSaving(true);
    setError(null);
    try {
      if (skip) {
        const next = { ...settings, setup: { ...settings.setup, completed: true } };
        onDone(await api.updateSettings(next), null);
        return;
      }
      const choices: LanguageChoice[] = picked.map((l) => ({
        targetLang: l.code,
        cefrLevel: l.level === UNSURE ? UNSURE_LEVEL : l.level,
      }));
      const p = await api.setUpLanguages(nativeLang, choices);
      const next: Settings = {
        ...settings,
        llm: { ...settings.llm, model: llm },
        stt: { ...settings.stt, whisperModel: whisper },
        setup: { ...settings.setup, completed: true, preset: presetId },
      };
      onDone(await api.updateSettings(next), p);
    } catch (e) {
      setError(errorMessage(e));
      setSaving(false);
    }
  }

  const preset = check?.presets.find((p) => p.id === presetId) ?? null;
  const presetName = preset ? m.presets[preset.id].name : "";
  const canGoOn = step === 1 ? picked.length > 0 : !!preset;

  return (
    <div className="fixed inset-0 z-10 flex items-center justify-center bg-slate-900/30 p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="setup-title"
        className="max-h-[90vh] w-full max-w-lg space-y-5 overflow-y-auto rounded-xl bg-white p-6 shadow-xl"
      >
        <div>
          <p className="text-xs font-medium tracking-wide text-indigo-700 uppercase">
            {t.stepOf(step, 3)}
          </p>
          <h2 id="setup-title" className="text-lg font-semibold">
            {t.stepTitles[step]}
          </h2>
        </div>

        {step === 1 && (
          <InterfaceLanguagePicker
            value={settings.ui.language}
            onChange={(l) => void saveInterfaceLanguage(l)}
          />
        )}

        {step === 1 && (
          <LanguageStep
            supported={supported}
            picked={picked}
            nativeLang={nativeLang}
            onToggle={toggle}
            onLevel={setLevel}
            onNative={setNativeLang}
          />
        )}

        {step === 2 && (
          <>
            <p className="text-sm text-slate-600">{t.hardwareIntro}</p>
            {check ? (
              <HardwareSummary check={check} />
            ) : (
              !error && <p className="text-sm text-slate-500">{t.checking}</p>
            )}
            {check && (
              <fieldset className="space-y-2">
                <legend className="mb-2 text-sm font-medium">{t.setupLegend}</legend>
                {check.presets.map((p) => (
                  <label
                    key={p.id}
                    className={`flex cursor-pointer gap-3 rounded-md border px-3 py-2 text-sm ${
                      p.id === presetId
                        ? "border-indigo-400 bg-indigo-50"
                        : "border-slate-200 hover:bg-slate-50"
                    }`}
                  >
                    <input
                      type="radio"
                      name="preset"
                      checked={p.id === presetId}
                      onChange={() => choose(p)}
                      className="mt-1 accent-indigo-600"
                    />
                    <span>
                      <span className="font-medium">{m.presets[p.id].name}</span>
                      {p.id === check.recommended && (
                        <span className="ml-2 rounded-full bg-indigo-100 px-2 py-0.5 text-xs text-indigo-800">
                          {t.recommended}
                        </span>
                      )}
                      <span className="block text-xs text-slate-600">
                        {m.presets[p.id].description}
                      </span>
                    </span>
                  </label>
                ))}
              </fieldset>
            )}
          </>
        )}

        {step === 3 && preset && check && (
          <>
            <section className="space-y-2">
              <h3 className="text-sm font-medium">{t.tutorModel}</h3>
              {models.length > 0 ? (
                <>
                  <select
                    value={llm ?? ""}
                    onChange={(e) => setLlm(e.target.value || null)}
                    className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                  >
                    <option value="">{t.chooseModel}</option>
                    {models.map((m) => (
                      <option key={m.name} value={m.name}>
                        {m.name}
                        {m.parameterSize ? ` (${m.parameterSize})` : ""}
                        {m.name === preset.suggestedLlm ? t.suggested : ""}
                      </option>
                    ))}
                  </select>
                  {!preset.suggestedLlm && (
                    <p className="text-xs text-amber-700">
                      {t.noModelFits(presetName, Math.floor(preset.llmMaxBillions))}
                    </p>
                  )}
                </>
              ) : (
                <div className="space-y-2 rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-900">
                  <p>{check.llmError ? t.ollamaUnreachable : t.noChatModels}</p>
                  {check.llmError && <p>{t.remoteOllama}</p>}
                  <p>
                    {t.installModel(Math.floor(preset.llmMaxBillions))}
                    <code className="mt-1 block rounded bg-white/70 px-2 py-1 font-mono text-xs select-all">
                      {"ollama pull <model>"}
                    </code>
                  </p>
                  <button
                    type="button"
                    onClick={() => void retry()}
                    className="rounded-md border border-amber-300 bg-white px-3 py-1 text-sm hover:bg-amber-100"
                  >
                    {m.common.retry}
                  </button>
                </div>
              )}
            </section>

            <section className="space-y-2">
              <h3 className="text-sm font-medium">{t.speechRecognition}</h3>
              <p className="text-xs text-slate-600">{t.presetUsesModel(presetName)}</p>
              <SpeechModelPicker selected={whisper} onSelect={setWhisper} />
            </section>

            <LanguageReadiness
              languages={picked
                .map((l) => supported.find((s) => s.code === l.code))
                .filter((l): l is SupportedLanguage => !!l)}
              whisper={whisper}
              preset={preset}
              settings={settings}
            />
          </>
        )}

        {error && <p className="text-sm text-red-700">{error}</p>}

        <div className="flex items-center justify-between gap-2 pt-1">
          <button
            type="button"
            onClick={() => void finish(true)}
            disabled={saving}
            className="rounded-md px-3 py-2 text-sm text-slate-600 hover:bg-slate-100"
          >
            {t.skip}
          </button>
          <div className="flex gap-2">
            {step > 1 && (
              <button
                type="button"
                onClick={() => setStep((s) => (s - 1) as Step)}
                className="rounded-md px-3 py-2 text-sm text-slate-700 hover:bg-slate-100"
              >
                {m.common.back}
              </button>
            )}
            {step < 3 ? (
              <button
                type="button"
                onClick={() => setStep((s) => (s + 1) as Step)}
                disabled={!canGoOn}
                className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                {m.common.next}
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void finish(false)}
                disabled={saving}
                className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                {llm ? t.start : t.finish}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

/** Step 1: a flag grid (multi-select), a level per language, the native language. */
function LanguageStep({
  supported,
  picked,
  nativeLang,
  onToggle,
  onLevel,
  onNative,
}: {
  supported: SupportedLanguage[];
  picked: { code: string; level: LevelPick }[];
  nativeLang: string;
  onToggle: (code: string) => void;
  onLevel: (code: string, level: LevelPick) => void;
  onNative: (code: string) => void;
}) {
  const m = useMessages();
  const t = m.wizard;
  return (
    <>
      <p className="text-sm text-slate-600">{t.pickIntro}</p>
      <div className="grid grid-cols-2 gap-2">
        {supported.map((pack) => {
          const l = languageView(supported, pack.code);
          const selected = picked.some((p) => p.code === l.code);
          return (
            <button
              key={l.code}
              type="button"
              onClick={() => onToggle(l.code)}
              aria-pressed={selected}
              className={`flex items-center gap-3 rounded-lg border px-3 py-2.5 text-left text-sm ${
                selected
                  ? "border-indigo-500 bg-indigo-50 ring-1 ring-indigo-500"
                  : "border-slate-200 hover:bg-slate-50"
              }`}
            >
              <Flag flag={l.flag} code={l.code} className="h-6" />
              <span className="min-w-0">
                <span className="block font-medium">{l.name}</span>
                <span className="block text-xs text-slate-500">{l.nativeName}</span>
              </span>
            </button>
          );
        })}
      </div>

      {picked.length > 0 && (
        <div className="space-y-2">
          <p className="text-sm font-medium">{t.yourLevel}</p>
          {picked.map((p) => {
            const lang = languageView(supported, p.code);
            return (
              <label key={p.code} className="flex items-center justify-between gap-3 text-sm">
                <span className="flex items-center gap-2">
                  <Flag flag={lang.flag} code={p.code} className="h-4" />
                  {lang.name}
                </span>
                <select
                  value={p.level}
                  onChange={(e) => onLevel(p.code, e.target.value as LevelPick)}
                  className="rounded-md border border-slate-300 px-2 py-1 text-sm"
                >
                  <option value={UNSURE}>{t.unsure}</option>
                  {CEFR_LEVELS.map((c) => (
                    <option key={c} value={c}>
                      {m.common.levels[c]}
                    </option>
                  ))}
                </select>
              </label>
            );
          })}
        </div>
      )}

      <label className="block space-y-1 text-sm">
        <span className="font-medium">{t.nativeLanguage}</span>
        <select
          value={nativeLang}
          onChange={(e) => onNative(e.target.value)}
          className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
        >
          {nativeLanguageOptions(m.common.preferNotToSay).map((l) => (
            <option key={l.code} value={l.code}>
              {l.name}
            </option>
          ))}
        </select>
        <span className="block text-xs text-slate-500">{t.nativeHint}</span>
      </label>
    </>
  );
}

/**
 * Step 3: per chosen language, the speech model it will use (the global pick
 * if it handles the language, else the preset's multilingual model, like
 * Rust `stt::resolve_model`) and whether a voice can speak it.
 */
function LanguageReadiness({
  languages,
  whisper,
  preset,
  settings,
}: {
  languages: SupportedLanguage[];
  whisper: string;
  preset: PresetOption;
  settings: Settings;
}) {
  const t = useMessages().wizard;
  const [catalog, setCatalog] = useState<ModelStatus[]>([]);
  const [voices, setVoices] = useState<Record<string, TtsInfo | string>>({});
  const codes = languages.map((l) => l.code).join(",");

  useEffect(() => {
    api
      .listModels()
      .then((m) => setCatalog(m.filter((x) => x.kind === "stt")))
      .catch(() => setCatalog([]));
  }, [whisper]);

  useEffect(() => {
    for (const code of codes.split(",").filter(Boolean)) {
      api
        .getTtsInfo(code)
        .then((info) => setVoices((v) => ({ ...v, [code]: info })))
        .catch((e: unknown) => setVoices((v) => ({ ...v, [code]: errorMessage(e) })));
    }
  }, [codes]);

  if (languages.length === 0) return null;

  return (
    <section className="space-y-2">
      <h3 className="text-sm font-medium">{t.yourLanguages}</h3>
      <ul className="space-y-2">
        {languages.map((l) => {
          const global = catalog.find((m) => m.id === whisper);
          const modelId =
            settings.stt.modelByLang[l.code] ??
            (global && supportsLanguage(global, l.code) ? whisper : preset.whisperMultilingual);
          const model = catalog.find((m) => m.id === modelId);
          return (
            <li key={l.code} className="rounded-md bg-slate-50 px-3 py-2 text-xs text-slate-700">
              <p className="mb-1 flex items-center gap-2 text-sm font-medium text-slate-900">
                <Flag flag={l.flag} code={l.code} className="h-4" />
                {languageView(languages, l.code).name}
              </p>
              <p>
                {t.speechModel(model?.name ?? modelId)}
                {model && !model.installed && (
                  <span className="text-slate-500">{t.notDownloaded}</span>
                )}
                {model?.installed && " ✓"}
              </p>
              <VoiceStatus info={voices[l.code]} voiceId={settings.tts.voiceByLang[l.code]} />
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function VoiceStatus({ info, voiceId }: { info: TtsInfo | string | undefined; voiceId?: string }) {
  const t = useMessages().wizard;
  if (info === undefined) return <p className="text-slate-500">{t.voiceChecking}</p>;
  if (typeof info === "string" || info.error) {
    const why = typeof info === "string" ? info : info.error ? errorMessage(info.error) : "";
    return <p className="text-amber-800">{t.voice(why)}</p>;
  }
  const engine = info.engines.find((e) => e.id === info.engine)?.name ?? info.engine;
  const voice = info.voices.find((v) => v.id === voiceId) ?? info.voices[0];
  return <p>{t.voice(`${engine}${voice ? ` · ${voice.name}` : ""} ✓`)}</p>;
}

function HardwareSummary({ check }: { check: HardwareCheck }) {
  const t = useMessages().wizard;
  const hw = check.hardware;
  const gb = Math.round(hw.totalMemoryBytes / 1024 ** 3);
  const cores = hw.physicalCores ?? hw.logicalCores;
  return (
    <div className="rounded-md bg-slate-50 px-3 py-2 text-sm">
      <p className="font-medium">{hw.chip || hw.arch}</p>
      <p className="text-slate-600">
        {t.hardware(gb, cores)}
        {hw.gpuSpeech ? t.gpuSpeech : ""}
      </p>
      {!hw.gpuSpeech && <p className="mt-1 text-xs text-slate-500">{t.cpuSpeech}</p>}
    </div>
  );
}
