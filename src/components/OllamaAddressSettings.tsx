import { useState } from "react";
import { api, DEFAULT_OLLAMA_URL, errorMessage, type LlmStatus, type Settings } from "../lib/ipc";

interface Props {
  settings: Settings;
  /** The address was saved: the tutor models now come from another server. */
  onSaved: (s: Settings) => void;
}

/**
 * Settings → Models → Advanced: which Ollama server to use (M13). Saves on
 * submit, not per keystroke, then checks that the server answers. The backend
 * validates and completes the address (`llm::ollama::normalize_url`).
 */
export function OllamaAddressSettings({ settings, onSaved }: Props) {
  const current = settings.llm.ollamaUrl;
  const [draft, setDraft] = useState(current);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<LlmStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function save(ollamaUrl: string) {
    setBusy(true);
    setStatus(null);
    setError(null);
    try {
      const next = await api.updateSettings({ ...settings, llm: { ...settings.llm, ollamaUrl } });
      setDraft(next.llm.ollamaUrl);
      onSaved(next);
      setStatus(await api.checkLlm());
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form
      className="space-y-2"
      onSubmit={(e) => {
        e.preventDefault();
        void save(draft);
      }}
    >
      <label htmlFor="ollama-address" className="block text-sm font-medium">
        Ollama address
      </label>
      <div className="flex gap-2">
        <input
          id="ollama-address"
          type="text"
          autoComplete="off"
          autoCapitalize="off"
          autoCorrect="off"
          spellCheck={false}
          placeholder={DEFAULT_OLLAMA_URL}
          value={draft}
          disabled={busy}
          onChange={(e) => setDraft(e.target.value)}
          className="min-w-0 flex-1 rounded-md border border-slate-300 px-3 py-1.5 font-mono text-sm"
        />
        <button
          type="submit"
          disabled={busy}
          className="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
        >
          {busy ? "Connecting…" : draft.trim() === current ? "Test" : "Save"}
        </button>
      </div>
      {current !== DEFAULT_OLLAMA_URL && (
        <button
          type="button"
          disabled={busy}
          onClick={() => void save(DEFAULT_OLLAMA_URL)}
          className="text-xs text-indigo-600 hover:underline disabled:opacity-50"
        >
          Use this computer ({DEFAULT_OLLAMA_URL})
        </button>
      )}

      <div role="status" className="text-sm">
        {status?.reachable && (
          <p className="text-emerald-700">
            ✓ Connected. {status.modelCount} chat {status.modelCount === 1 ? "model" : "models"}{" "}
            found.
          </p>
        )}
        {status && !status.reachable && (
          <p className="text-amber-800">Saved, but there&apos;s no answer yet. {status.error}</p>
        )}
        {error && <p className="text-red-700">{error}</p>}
      </div>

      <p className="text-xs text-slate-500">
        To use Ollama on another computer, enter its IP and port, for example{" "}
        <code className="font-mono">192.168.1.50:11434</code>. Start Ollama there with{" "}
        <code className="font-mono">OLLAMA_HOST=0.0.0.0</code> so it accepts connections. Your
        conversations are sent to that computer, unencrypted unless the address starts with https,
        so only use a server and network you trust. Phonon voices come from it too.
      </p>
    </form>
  );
}
