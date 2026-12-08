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
import { CEFR_DESCRIPTIONS, NATIVE_LANGUAGES, supportsLanguage } from "../lib/languages";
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
}

/** "I'm not sure" in the level picker; saved as A2. */
const UNSURE = "unsure";
const UNSURE_LEVEL: CefrLevel = "A2";
type LevelPick = CefrLevel | typeof UNSURE;

type Step = 1 | 2 | 3;
const STEP_TITLES: Record<Step, string> = {
  1: "What do you want to practice?",
  2: "Welcome to Yappa",
  3: "Choose your models",
};

/**
 * First run: the languages to practice, a hardware check with a preset, then
 * the tutor and speech models, with what each chosen language will use.
 */
export function SetupWizard({ settings, profile, supported, onDone }: Props) {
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
            Setup · step {step} of 3
          </p>
          <h2 id="setup-title" className="text-lg font-semibold">
            {STEP_TITLES[step]}
          </h2>
        </div>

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
            <p className="text-sm text-slate-600">
              Everything runs on your computer, so the right setup depends on it. Here's what we
              found:
            </p>
            {check ? (
              <HardwareSummary check={check} />
            ) : (
              !error && <p className="text-sm text-slate-500">Checking your computer…</p>
            )}
            {check && (
              <fieldset className="space-y-2">
                <legend className="mb-2 text-sm font-medium">Setup</legend>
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
                      <span className="font-medium">{p.name}</span>
                      {p.id === check.recommended && (
                        <span className="ml-2 rounded-full bg-indigo-100 px-2 py-0.5 text-xs text-indigo-800">
                          Recommended
                        </span>
                      )}
                      <span className="block text-xs text-slate-600">{p.description}</span>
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
              <h3 className="text-sm font-medium">Tutor model</h3>
              {models.length > 0 ? (
                <>
                  <select
                    value={llm ?? ""}
                    onChange={(e) => setLlm(e.target.value || null)}
                    className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                  >
                    <option value="">Choose a model…</option>
                    {models.map((m) => (
                      <option key={m.name} value={m.name}>
                        {m.name}
                        {m.parameterSize ? ` (${m.parameterSize})` : ""}
                        {m.name === preset.suggestedLlm ? " · suggested" : ""}
                      </option>
                    ))}
                  </select>
                  {!preset.suggestedLlm && (
                    <p className="text-xs text-amber-700">
                      None of your models fit the {preset.name} setup. Install one with about{" "}
                      {Math.floor(preset.llmMaxBillions)}B parameters or fewer from
                      ollama.com/library, or pick one above anyway.
                    </p>
                  )}
                </>
              ) : (
                <div className="space-y-2 rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-900">
                  <p>
                    {check.llmError
                      ? "Yappa can't reach Ollama, which runs the tutor. Open the Ollama app, then retry."
                      : "Ollama has no chat models yet."}
                  </p>
                  {check.llmError && (
                    <p>
                      Is Ollama on another computer? Finish setup, then enter its address in
                      Settings → Models → Advanced.
                    </p>
                  )}
                  <p>
                    Install a chat model with about {Math.floor(preset.llmMaxBillions)}B parameters
                    or fewer from ollama.com/library, for example:
                    <code className="mt-1 block rounded bg-white/70 px-2 py-1 font-mono text-xs select-all">
                      ollama pull &lt;model&gt;
                    </code>
                  </p>
                  <button
                    type="button"
                    onClick={() => void retry()}
                    className="rounded-md border border-amber-300 bg-white px-3 py-1 text-sm hover:bg-amber-100"
                  >
                    Retry
                  </button>
                </div>
              )}
            </section>

            <section className="space-y-2">
              <h3 className="text-sm font-medium">Speech recognition</h3>
              <p className="text-xs text-slate-600">
                The {preset.name} setup uses the highlighted model. You can download it now or later
                in Settings.
              </p>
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
            Skip setup
          </button>
          <div className="flex gap-2">
            {step > 1 && (
              <button
                type="button"
                onClick={() => setStep((s) => (s - 1) as Step)}
                className="rounded-md px-3 py-2 text-sm text-slate-700 hover:bg-slate-100"
              >
                Back
              </button>
            )}
            {step < 3 ? (
              <button
                type="button"
                onClick={() => setStep((s) => (s + 1) as Step)}
                disabled={!canGoOn}
                className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                Next
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void finish(false)}
                disabled={saving}
                className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                {llm ? "Start practicing" : "Finish"}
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
  return (
    <>
      <p className="text-sm text-slate-600">
        Pick one or more. Each language gets its own conversations, level and progress, and you can
        add more later.
      </p>
      <div className="grid grid-cols-2 gap-2">
        {supported.map((l) => {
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
          <p className="text-sm font-medium">Your level</p>
          {picked.map((p) => {
            const lang = supported.find((s) => s.code === p.code);
            return (
              <label key={p.code} className="flex items-center justify-between gap-3 text-sm">
                <span className="flex items-center gap-2">
                  <Flag flag={lang?.flag ?? ""} code={p.code} className="h-4" />
                  {lang?.name ?? p.code}
                </span>
                <select
                  value={p.level}
                  onChange={(e) => onLevel(p.code, e.target.value as LevelPick)}
                  className="rounded-md border border-slate-300 px-2 py-1 text-sm"
                >
                  <option value={UNSURE}>I'm not sure (start at A2)</option>
                  {CEFR_LEVELS.map((c) => (
                    <option key={c} value={c}>
                      {CEFR_DESCRIPTIONS[c]}
                    </option>
                  ))}
                </select>
              </label>
            );
          })}
        </div>
      )}

      <label className="block space-y-1 text-sm">
        <span className="font-medium">Your native language</span>
        <select
          value={nativeLang}
          onChange={(e) => onNative(e.target.value)}
          className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
        >
          {NATIVE_LANGUAGES.map((l) => (
            <option key={l.code} value={l.code}>
              {l.name}
            </option>
          ))}
        </select>
        <span className="block text-xs text-slate-500">
          At beginner levels, corrections are explained in it.
        </span>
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
      <h3 className="text-sm font-medium">Your languages</h3>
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
                {l.name}
              </p>
              <p>
                Speech recognition: {model?.name ?? modelId}
                {model && !model.installed && (
                  <span className="text-slate-500">
                    {" "}
                    · not downloaded yet (Settings → Speech recognition)
                  </span>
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
  if (info === undefined) return <p className="text-slate-500">Voice: checking…</p>;
  if (typeof info === "string" || info.error) {
    const why = typeof info === "string" ? info : info.error;
    return <p className="text-amber-800">Voice: {why}</p>;
  }
  const engine = info.engines.find((e) => e.id === info.engine)?.name ?? info.engine;
  const voice = info.voices.find((v) => v.id === voiceId) ?? info.voices[0];
  return (
    <p>
      Voice: {engine}
      {voice ? ` · ${voice.name}` : ""} ✓
    </p>
  );
}

function HardwareSummary({ check }: { check: HardwareCheck }) {
  const hw = check.hardware;
  const gb = Math.round(hw.totalMemoryBytes / 1024 ** 3);
  const cores = hw.physicalCores ?? hw.logicalCores;
  return (
    <div className="rounded-md bg-slate-50 px-3 py-2 text-sm">
      <p className="font-medium">{hw.chip || hw.arch}</p>
      <p className="text-slate-600">
        {gb} GB memory · {cores} cores
        {hw.gpuSpeech ? " · speech runs on the GPU" : ""}
      </p>
      {!hw.gpuSpeech && (
        <p className="mt-1 text-xs text-slate-500">
          Speech recognition runs on the processor here, so we suggest a lighter setup.
        </p>
      )}
    </div>
  );
}
