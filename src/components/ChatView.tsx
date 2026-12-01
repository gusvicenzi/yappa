import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { api, errorMessage, type Message } from "../lib/ipc";

interface Props {
  sessionId: string;
  model: string;
  /** Called after each completed turn (to refresh the session list). */
  onTurnDone: () => void;
  onBusyChange: (busy: boolean) => void;
}

export function ChatView({ sessionId, model, onTurnDone, onBusyChange }: Props) {
  const [messages, setMessages] = useState<Message[]>([]);
  const [draft, setDraft] = useState("");
  const [streaming, setStreaming] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const bottomRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    // App renders ChatView with `key={sessionId}`, so state starts fresh for
    // each session; this effect only loads the history.
    let cancelled = false;
    api
      .getSessionMessages(sessionId)
      .then((m) => !cancelled && setMessages(m))
      .catch((e: unknown) => !cancelled && setError(errorMessage(e)));
    inputRef.current?.focus();
    return () => {
      cancelled = true;
    };
  }, [sessionId]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ block: "end" });
  }, [messages, streaming]);

  const busy = streaming !== null;

  async function send(e?: FormEvent) {
    e?.preventDefault();
    const text = draft.trim();
    if (!text || busy) return;

    setDraft("");
    setError(null);
    setStreaming("");
    onBusyChange(true);
    try {
      await api.sendTextMessage(sessionId, text, (event) => {
        switch (event.type) {
          case "userMessage":
            setMessages((m) => [...m, event.message]);
            break;
          case "tutorDelta":
            setStreaming((s) => (s ?? "") + event.text);
            break;
          case "turnDone":
            setMessages((m) => [...m, event.message]);
            break;
        }
      });
      onTurnDone();
    } catch (err) {
      setError(errorMessage(err));
      // Give the learner their text back if it never got saved.
      setMessages((m) => {
        if (!m.some((msg) => msg.role === "user" && msg.text === text)) setDraft(text);
        return m;
      });
    } finally {
      setStreaming(null);
      onBusyChange(false);
      inputRef.current?.focus();
    }
  }

  function onKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      void send();
    }
  }

  return (
    <section className="flex h-full min-w-0 flex-1 flex-col">
      <header className="flex items-center justify-between border-b border-slate-200 bg-white px-6 py-3">
        <h2 className="text-sm font-medium text-slate-700">Conversation</h2>
        <span className="font-mono text-xs text-slate-500">{model}</span>
      </header>

      <div className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto flex max-w-2xl flex-col gap-3">
          {messages.length === 0 && !busy && (
            <p className="py-12 text-center text-slate-500">
              Say hello! Write anything in English to start the conversation.
            </p>
          )}
          {messages.map((m) => (
            <Bubble key={m.id} role={m.role} text={m.text} />
          ))}
          {streaming !== null && (
            <Bubble role="tutor" text={streaming} pending={streaming.length === 0} />
          )}
          <div ref={bottomRef} />
        </div>
      </div>

      {error && (
        <p className="mx-6 mb-2 rounded-md border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700">
          {error}
        </p>
      )}

      <form onSubmit={send} className="border-t border-slate-200 bg-white px-6 py-4">
        <div className="mx-auto flex max-w-2xl items-end gap-2">
          <textarea
            ref={inputRef}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={onKeyDown}
            rows={2}
            maxLength={2000}
            placeholder="Type in English… (Enter to send, Shift+Enter for a new line)"
            className="min-h-[44px] flex-1 resize-none rounded-md border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
          />
          <button
            type="submit"
            disabled={busy || draft.trim().length === 0}
            className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            Send
          </button>
        </div>
      </form>
    </section>
  );
}

function Bubble({ role, text, pending }: { role: string; text: string; pending?: boolean }) {
  const mine = role === "user";
  return (
    <div className={`flex ${mine ? "justify-end" : "justify-start"}`}>
      <div
        className={`max-w-[80%] rounded-2xl px-4 py-2 text-[15px] leading-relaxed whitespace-pre-wrap ${
          mine ? "bg-indigo-600 text-white" : "border border-slate-200 bg-white text-slate-900"
        }`}
      >
        {pending ? <span className="animate-pulse text-slate-400">…</span> : text}
      </div>
    </div>
  );
}
