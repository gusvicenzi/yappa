import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import {
  api,
  type AnalysisReady,
  type AnalysisStatus,
  type Correction,
  type Message,
} from "../lib/ipc";

interface Props {
  sessionId: string;
  /** The conversation so far; only the learner's messages are shown. */
  messages: Message[];
}

/**
 * Feedback on the learner's messages, beside the chat. Analysis runs in the
 * background after each turn, so the panel keeps itself up to date from the
 * `analysis://ready` event instead of waiting on the turn.
 */
export function CorrectionsPanel({ sessionId, messages }: Props) {
  const [corrections, setCorrections] = useState<Correction[]>([]);
  /** Status updates from events, newer than the `messages` prop. */
  const [statuses, setStatuses] = useState<Record<string, AnalysisStatus>>({});
  const [loadError, setLoadError] = useState(false);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let cancelled = false;
    const load = () =>
      api
        .getSessionCorrections(sessionId)
        .then((rows) => {
          if (cancelled) return;
          setCorrections(rows);
          setLoadError(false);
        })
        .catch(() => !cancelled && setLoadError(true));

    void load();
    const off = listen<AnalysisReady>("analysis://ready", (e) => {
      if (e.payload.sessionId !== sessionId) return;
      setStatuses((s) => ({ ...s, [e.payload.messageId]: e.payload.status }));
      void load();
    });
    return () => {
      cancelled = true;
      void off.then((f) => f());
    };
  }, [sessionId]);

  const learnerMessages = messages.filter((m) => m.role === "user");
  const byMessage = new Map<string, Correction[]>();
  for (const c of corrections) {
    const list = byMessage.get(c.messageId) ?? [];
    list.push(c);
    byMessage.set(c.messageId, list);
  }
  const total = corrections.length;

  // Keep the newest feedback in view as it arrives.
  useEffect(() => {
    // Scroll only this list. `scrollIntoView` would also scroll every ancestor,
    // the window included, and push the app up out of view.
    const list = listRef.current;
    if (list) list.scrollTop = list.scrollHeight;
  }, [total, learnerMessages.length]);

  return (
    <aside className="hidden w-80 shrink-0 flex-col border-l border-slate-200 bg-white lg:flex">
      <header className="flex items-baseline justify-between border-b border-slate-200 px-4 py-3">
        <h2 className="text-sm font-medium text-slate-700">Feedback</h2>
        {total > 0 && (
          <span className="text-xs text-slate-500">
            {total} {total === 1 ? "correction" : "corrections"}
          </span>
        )}
      </header>

      <div ref={listRef} className="min-h-0 flex-1 overflow-y-auto px-4 py-4">
        {learnerMessages.length === 0 ? (
          <p className="pt-8 text-center text-sm text-slate-500">
            Corrections for what you say will show up here.
          </p>
        ) : (
          <ol className="flex flex-col gap-4">
            {learnerMessages.map((m) => (
              <MessageFeedback
                key={m.id}
                message={m}
                status={statuses[m.id] ?? m.analysisStatus}
                corrections={byMessage.get(m.id) ?? []}
              />
            ))}
          </ol>
        )}
        {loadError && (
          <p className="mt-4 text-center text-xs text-red-600">Couldn't load corrections.</p>
        )}
      </div>
    </aside>
  );
}

function MessageFeedback({
  message,
  status,
  corrections,
}: {
  message: Message;
  status: AnalysisStatus;
  corrections: Correction[];
}) {
  return (
    <li>
      <p className="mb-1.5 line-clamp-2 text-xs text-slate-500">“{message.text}”</p>
      {corrections.length > 0 ? (
        <ul className="flex flex-col gap-2">
          {corrections.map((c) => (
            <CorrectionCard key={c.id} correction={c} />
          ))}
        </ul>
      ) : (
        <StatusLine status={status} />
      )}
    </li>
  );
}

function StatusLine({ status }: { status: AnalysisStatus }) {
  switch (status) {
    case "pending":
      return <p className="animate-pulse text-xs text-slate-400">Checking…</p>;
    case "done":
      return <p className="text-xs text-emerald-600">✓ Looks good</p>;
    case "failed":
      return <p className="text-xs text-slate-400">Couldn't check this one.</p>;
    case "none":
      // Said before corrections existed; nothing to show.
      return <p className="text-xs text-slate-300">Not checked</p>;
  }
}

const KIND_STYLE: Record<Correction["kind"], string> = {
  grammar: "bg-indigo-50 text-indigo-700",
  vocabulary: "bg-amber-50 text-amber-700",
  naturalness: "bg-emerald-50 text-emerald-700",
  pronunciation: "bg-rose-50 text-rose-700",
};

const SEVERITY_LABEL = ["", "Minor", "Mistake", "Unclear"];

/** One correction, as a list item (also the tutorial's example). */
export function CorrectionCard({ correction: c }: { correction: Correction }) {
  return (
    <li className="rounded-lg border border-slate-200 px-3 py-2">
      <div className="mb-1 flex items-center gap-2">
        <span className={`rounded px-1.5 py-0.5 text-[11px] font-medium ${KIND_STYLE[c.kind]}`}>
          {c.kind}
        </span>
        <span className="text-[11px] text-slate-400" aria-label={`severity ${c.severity} of 3`}>
          {SEVERITY_LABEL[c.severity] ?? ""}
        </span>
      </div>
      <p className="text-sm leading-snug">
        <span className="text-rose-600 line-through decoration-rose-300">{c.original}</span>
        <span className="mx-1.5 text-slate-400" aria-hidden>
          →
        </span>
        <span className="sr-only">should be</span>
        <span className="font-medium text-emerald-700">{c.suggestion}</span>
      </p>
      <p className="mt-1 text-xs leading-relaxed text-slate-600">{c.explanation}</p>
    </li>
  );
}
