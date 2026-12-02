import { useEffect, useState } from "react";
import { api, errorMessage } from "../lib/ipc";

/**
 * Settings → Models → Google Cloud voices (M8): save or remove the API key.
 * The key goes straight to the OS keychain; the UI only ever learns whether
 * one is saved, never the key itself.
 */
export function CloudVoicesSettings() {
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
      <h3 className="text-sm font-medium">Google Cloud voices</h3>
      <p className="text-xs text-slate-500">
        Natural voices for every language, including Italian. Optional: once a key is saved, pick
        &quot;Google Cloud&quot; for a language under Languages. Only the tutor&apos;s replies in
        those languages are sent to Google. The free tier covers about 1 million characters a month
        of Chirp 3 HD voices.
      </p>

      {saved === null && !error ? (
        <p className="text-sm text-slate-500">Checking the keychain…</p>
      ) : saved && !editing ? (
        <div className="flex items-center gap-3 text-sm">
          <span className="text-emerald-700">✓ API key saved in your keychain</span>
          <button
            type="button"
            onClick={() => setEditing(true)}
            className="text-xs text-indigo-600 hover:underline"
          >
            Replace
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void save(null)}
            className="text-xs text-red-700 hover:underline disabled:opacity-50"
          >
            Remove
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
            aria-label="Google Cloud API key"
            placeholder="Paste your API key"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            className="min-w-0 flex-1 rounded-md border border-slate-300 px-3 py-1.5 font-mono text-sm"
          />
          <button
            type="submit"
            disabled={busy || !draft.trim()}
            className="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
          >
            Save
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
              Cancel
            </button>
          )}
        </form>
      )}

      {!saved && (
        <details className="text-xs text-slate-600">
          <summary className="cursor-pointer text-indigo-600">How to get a key</summary>
          <ol className="mt-1 list-decimal space-y-0.5 pl-5">
            <li>In console.cloud.google.com, create a project (billing must be turned on).</li>
            <li>APIs &amp; Services → Library: enable &quot;Cloud Text-to-Speech API&quot;.</li>
            <li>
              APIs &amp; Services → Credentials → Create credentials → API key. Under API
              restrictions, allow only the Cloud Text-to-Speech API.
            </li>
            <li>Paste the key here.</li>
          </ol>
        </details>
      )}

      {error && <p className="text-sm text-red-700">{error}</p>}
    </div>
  );
}
