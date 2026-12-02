import { useCallback, useEffect, useState } from "react";
import {
  api,
  errorMessage,
  type HardwareCheck,
  type ModelInfo,
  type PresetId,
  type PresetOption,
  type Settings,
} from "../lib/ipc";
import { SpeechModelPicker } from "./SpeechModelPicker";

interface Props {
  settings: Settings;
  /** Called with the saved settings when the wizard is finished or skipped. */
  onDone: (s: Settings) => void;
}

/** First run: check the hardware, pick a preset, then the tutor and speech models. */
export function SetupWizard({ settings, onDone }: Props) {
  const [check, setCheck] = useState<HardwareCheck | null>(null);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [step, setStep] = useState<1 | 2>(1);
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

  async function finish(skip: boolean) {
    setSaving(true);
    setError(null);
    try {
      const next: Settings = skip
        ? { ...settings, setup: { ...settings.setup, completed: true } }
        : {
            ...settings,
            llm: { ...settings.llm, model: llm },
            stt: { ...settings.stt, whisperModel: whisper },
            setup: { completed: true, preset: presetId },
          };
      onDone(await api.updateSettings(next));
    } catch (e) {
      setError(errorMessage(e));
      setSaving(false);
    }
  }

  const preset = check?.presets.find((p) => p.id === presetId) ?? null;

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
            Setup · step {step} of 2
          </p>
          <h2 id="setup-title" className="text-lg font-semibold">
            {step === 1 ? "Welcome to Yappa" : "Choose your models"}
          </h2>
        </div>

        {step === 1 ? (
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
        ) : (
          preset &&
          check && (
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
                    <p>
                      Install a chat model with about {Math.floor(preset.llmMaxBillions)}B
                      parameters or fewer from ollama.com/library, for example:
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
                  The {preset.name} setup uses the highlighted model. You can download it now or
                  later in Settings.
                </p>
                <SpeechModelPicker selected={whisper} onSelect={setWhisper} />
              </section>
            </>
          )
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
            {step === 2 && (
              <button
                type="button"
                onClick={() => setStep(1)}
                className="rounded-md px-3 py-2 text-sm text-slate-700 hover:bg-slate-100"
              >
                Back
              </button>
            )}
            {step === 1 ? (
              <button
                type="button"
                onClick={() => setStep(2)}
                disabled={!preset}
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
