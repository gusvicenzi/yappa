import { useState } from "react";
import { CEFR_LEVELS, type CefrLevel, type SupportedLanguage } from "../lib/ipc";
import { CEFR_DESCRIPTIONS } from "../lib/languages";
import { Flag } from "./flags/Flag";

/** Pick a supported language (flag grid) and a level, then add it. */
export function AddLanguageDialog({
  supported,
  added,
  onAdd,
  onCancel,
}: {
  supported: SupportedLanguage[];
  /** Codes the learner already studies (shown, but not pickable). */
  added: string[];
  onAdd: (code: string, level: CefrLevel) => Promise<void>;
  onCancel: () => void;
}) {
  const available = supported.filter((l) => !added.includes(l.code));
  const [code, setCode] = useState<string | null>(available[0]?.code ?? null);
  const [level, setLevel] = useState<CefrLevel>("A2");
  const [saving, setSaving] = useState(false);

  async function submit() {
    if (!code) return;
    setSaving(true);
    try {
      await onAdd(code, level);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-20 flex items-center justify-center bg-slate-900/40 p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-language-title"
        className="w-full max-w-md space-y-4 rounded-xl bg-white p-6 shadow-xl"
      >
        <h3 id="add-language-title" className="text-base font-semibold">
          Add a language
        </h3>

        <div className="grid grid-cols-2 gap-2">
          {supported.map((l) => {
            const isAdded = added.includes(l.code);
            const selected = l.code === code;
            return (
              <button
                key={l.code}
                type="button"
                disabled={isAdded}
                onClick={() => setCode(l.code)}
                aria-pressed={selected}
                className={`flex items-center gap-3 rounded-lg border px-3 py-2.5 text-left text-sm disabled:cursor-default disabled:opacity-50 ${
                  selected
                    ? "border-indigo-500 bg-indigo-50 ring-1 ring-indigo-500"
                    : "border-slate-200 hover:bg-slate-50"
                }`}
              >
                <Flag flag={l.flag} code={l.code} className="h-6" />
                <span className="min-w-0">
                  <span className="block font-medium">{l.name}</span>
                  <span className="block text-xs text-slate-500">
                    {isAdded ? "Already added" : l.nativeName}
                  </span>
                </span>
              </button>
            );
          })}
        </div>

        {available.length === 0 ? (
          <p className="text-sm text-slate-600">
            You're already practicing every language Yappa supports. More are coming.
          </p>
        ) : (
          <div className="space-y-2">
            <label htmlFor="add-language-level" className="text-sm font-medium">
              Your level
            </label>
            <select
              id="add-language-level"
              value={level}
              onChange={(e) => setLevel(e.target.value as CefrLevel)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
            >
              {CEFR_LEVELS.map((l) => (
                <option key={l} value={l}>
                  {CEFR_DESCRIPTIONS[l]}
                </option>
              ))}
            </select>
            <p className="text-xs text-slate-500">
              Not sure? Start at A2. You can change it later in Settings.
            </p>
          </div>
        )}

        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            className="rounded-md px-3 py-2 text-sm text-slate-700 hover:bg-slate-100"
          >
            {available.length === 0 ? "Close" : "Cancel"}
          </button>
          {available.length > 0 && (
            <button
              type="button"
              onClick={() => void submit()}
              disabled={!code || saving}
              className="rounded-md bg-indigo-600 px-3 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              Add language
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
