import { useEffect, useState } from "react";
import { useMessages } from "../i18n";
import { api, errorMessage } from "../lib/ipc";

/**
 * Settings → Models → Google Cloud voices (M8): save or remove the API key.
 * The key goes straight to the OS keychain; the UI only ever learns whether
 * one is saved, never the key itself.
 */
export function CloudVoicesSettings() {
  const t = useMessages().cloudVoices;
  const [saved, setSaved] = useState<boolean | null>(null);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .cloudKeyStatus()
      .then((list) => setSaved(list.some((k) => k.provider === "google-tts" && k.saved)))
      .catch((e: unknown) => setError(errorMessage(e)));
  }, []);

  async function save(key: string | null) {
    setBusy(true);
    setError(null);
    try {
      await api.setCloudKey("google-tts", key);
      setSaved(key !== null);
      setEditing(false);
      setDraft("");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-2">
      <h3 className="text-sm font-medium">{t.title}</h3>
      <p className="text-xs text-slate-500">{t.intro}</p>

      {saved === null && !error ? (
        <p className="text-sm text-slate-500">{t.checking}</p>
      ) : saved && !editing ? (
        <div className="flex items-center gap-3 text-sm">
          <span className="text-emerald-700">{t.saved}</span>
          <button
            type="button"
            onClick={() => setEditing(true)}
            className="text-xs text-indigo-600 hover:underline"
          >
            {t.replace}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void save(null)}
            className="text-xs text-red-700 hover:underline disabled:opacity-50"
          >
            {t.remove}
          </button>
        </div>
      ) : (
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (draft.trim()) void save(draft);
          }}
        >
          <input
            type="password"
            autoComplete="off"
            spellCheck={false}
            aria-label={t.keyLabel}
            placeholder={t.keyPlaceholder}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            className="min-w-0 flex-1 rounded-md border border-slate-300 px-3 py-1.5 font-mono text-sm"
          />
          <button
            type="submit"
            disabled={busy || !draft.trim()}
            className="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
          >
            {t.save}
          </button>
          {saved && (
            <button
              type="button"
              onClick={() => {
                setEditing(false);
                setDraft("");
              }}
              className="rounded-md px-2 py-1.5 text-sm text-slate-600 hover:bg-slate-100"
            >
              {t.cancel}
            </button>
          )}
        </form>
      )}

      {!saved && (
        <details className="text-xs text-slate-600">
          <summary className="cursor-pointer text-indigo-600">{t.howTo}</summary>
          <ol className="mt-1 list-decimal space-y-0.5 pl-5">
            {t.steps.map((step) => (
              <li key={step}>{step}</li>
            ))}
          </ol>
        </details>
      )}

      {error && <p className="text-sm text-red-700">{error}</p>}
    </div>
  );
}
