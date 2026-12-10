import { useCallback, useEffect, useState } from "react";
import { useMessages } from "../i18n";
import { api, errorMessage, isAppError, type LlmStatus } from "../lib/ipc";

/** How often to re-check while the provider is down, so the banner clears
 *  on its own once the learner starts Ollama. */
const POLL_MS = 5000;

/**
 * Tracks whether the LLM provider answers (M5.6). Checks on mount, when the
 * window regains focus, every few seconds while it's down, and on `recheck()`.
 */
export function useLlmStatus() {
  const [status, setStatus] = useState<LlmStatus | null>(null);
  const [checking, setChecking] = useState(false);

  const recheck = useCallback(async () => {
    setChecking(true);
    try {
      setStatus(await api.checkLlm());
    } catch (e) {
      // `check_llm` never fails on its own; this is an IPC-level problem.
      const error = isAppError(e)
        ? e
        : { kind: "tauri" as const, message: e instanceof Error ? e.message : String(e) };
      setStatus({ provider: "", reachable: false, modelCount: 0, error });
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    // From a timer so the effect itself sets no state.
    const first = setTimeout(() => void recheck(), 0);
    const onFocus = () => void recheck();
    window.addEventListener("focus", onFocus);
    return () => {
      clearTimeout(first);
      window.removeEventListener("focus", onFocus);
    };
  }, [recheck]);

  const down = status !== null && !status.reachable;
  useEffect(() => {
    if (!down) return;
    const timer = setInterval(() => void recheck(), POLL_MS);
    return () => clearInterval(timer);
  }, [down, recheck]);

  return { status, checking, recheck };
}

/** "Ollama isn't running" banner with a Retry button. Hidden while reachable. */
export function LlmBanner({
  status,
  checking,
  onRetry,
}: {
  status: LlmStatus | null;
  checking: boolean;
  onRetry: () => void;
}) {
  const t = useMessages().llmBanner;
  const m = useMessages().common;
  if (!status || status.reachable) return null;
  const name = status.provider === "ollama" ? "Ollama" : null;

  return (
    <div
      role="alert"
      className="flex items-start gap-3 border-b border-amber-200 bg-amber-50 px-6 py-3 text-sm text-amber-900"
    >
      <div className="min-w-0 flex-1">
        <p className="font-medium">{t.unreachable(name)}</p>
        {status.error && <p className="mt-0.5 text-amber-800">{errorMessage(status.error)}</p>}
      </div>
      <button
        type="button"
        onClick={onRetry}
        disabled={checking}
        className="shrink-0 rounded-md border border-amber-300 bg-white px-3 py-1 font-medium hover:bg-amber-100 disabled:opacity-60"
      >
        {checking ? t.checking : m.retry}
      </button>
    </div>
  );
}
