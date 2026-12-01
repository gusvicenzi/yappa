import { listen } from "@tauri-apps/api/event";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
} from "react";
import { api, errorMessage, type Message, type TurnEvent, type VadState } from "../lib/ipc";
import { CorrectionsPanel } from "./CorrectionsPanel";
import { PushToTalk } from "./PushToTalk";

interface Props {
  sessionId: string;
  model: string;
  /** Called after each completed turn (to refresh the session list). */
  onTurnDone: () => void;
  onBusyChange: (busy: boolean) => void;
  /** Hands-free mode (saved in settings): listen and end turns automatically. */
  handsFree: boolean;
  onHandsFreeChange: (on: boolean) => void;
}

/**
 * What the turn is doing right now. `listening` is hands-free waiting for
 * the learner to start talking; it isn't "busy" (you can still type).
 */
type Phase = "idle" | "listening" | "recording" | "transcribing" | "replying";

interface WordView {
  text: string;
  confidence: number;
}

export function ChatView({
  sessionId,
  model,
  onTurnDone,
  onBusyChange,
  handsFree,
  onHandsFreeChange,
}: Props) {
  const [messages, setMessages] = useState<Message[]>([]);
  const [words, setWords] = useState<Record<string, WordView[]>>({});
  const [draft, setDraft] = useState("");
  const [streaming, setStreaming] = useState<string | null>(null);
  const [phase, setPhase] = useState<Phase>("idle");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** The tutor's voice is playing (from the `tts://state` event). */
  const [speaking, setSpeaking] = useState(false);
  const bottomRef = useRef<HTMLDivElement>(null);
  /** Latest phase, for event listeners that outlive a render. */
  const phaseRef = useRef<Phase>("idle");
  useEffect(() => {
    phaseRef.current = phase;
  }, [phase]);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    // App renders ChatView with `key={sessionId}`, so state starts fresh for
    // each session; this effect only loads the history.
    let cancelled = false;
    Promise.all([api.getSessionMessages(sessionId), api.getSessionWords(sessionId)])
      .then(([msgs, ws]) => {
        if (cancelled) return;
        setMessages(msgs);
        const byMessage: Record<string, WordView[]> = {};
        for (const w of ws) {
          (byMessage[w.messageId] ??= []).push({ text: w.word, confidence: w.confidence });
        }
        setWords(byMessage);
      })
      .catch((e: unknown) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [sessionId]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ block: "end" });
  }, [messages, streaming, phase]);

  useEffect(() => onBusyChange(phase !== "idle" && phase !== "listening"), [phase, onBusyChange]);

  // Leaving the conversation (or the app re-rendering it) closes the mic.
  useEffect(
    () => () => {
      if (phaseRef.current === "listening" || phaseRef.current === "recording") {
        void api.cancelRecording().catch(() => {});
      }
    },
    [],
  );

  useEffect(() => {
    const offState = listen<{ playing: boolean }>("tts://state", (e) =>
      setSpeaking(e.payload.playing),
    );
    const offError = listen<{ message: string }>("tts://error", (e) =>
      setNotice(`The tutor's voice isn't available: ${e.payload.message}`),
    );
    return () => {
      void offState.then((off) => off());
      void offError.then((off) => off());
    };
  }, []);

  function stopSpeaking() {
    void api.stopPlayback();
    setSpeaking(false);
  }

  const busy = phase !== "idle" && phase !== "listening";

  function onTurnEvent(event: TurnEvent) {
    switch (event.type) {
      case "transcribing":
        setPhase("transcribing");
        break;
      case "nothingHeard":
        setNotice(
          handsFree
            ? "I didn't catch that. Try again."
            : "I didn't catch that. Hold the button while you speak.",
        );
        break;
      case "userMessage":
        setMessages((m) => [...m, event.message]);
        if (event.words.length > 0) {
          setWords((w) => ({
            ...w,
            [event.message.id]: event.words.map((x) => ({
              text: x.text,
              confidence: x.confidence,
            })),
          }));
        }
        setPhase("replying");
        setStreaming("");
        break;
      case "tutorDelta":
        setStreaming((s) => (s ?? "") + event.text);
        break;
      case "turnDone":
        setMessages((m) => [...m, event.message]);
        setStreaming(null);
        break;
    }
  }

  function finishTurn() {
    setStreaming(null);
    setPhase("idle");
  }

  async function send(e?: FormEvent) {
    e?.preventDefault();
    const text = draft.trim();
    if (!text || busy) return;

    setDraft("");
    setError(null);
    setNotice(null);
    if (phase === "listening") await api.cancelRecording().catch(() => {});
    setPhase("replying");
    try {
      await api.sendTextMessage(sessionId, text, onTurnEvent);
      onTurnDone();
    } catch (err) {
      setError(errorMessage(err));
      // Give the learner their text back if it never got saved.
      setMessages((m) => {
        if (!m.some((msg) => msg.role === "user" && msg.text === text)) setDraft(text);
        return m;
      });
    } finally {
      finishTurn();
      inputRef.current?.focus();
    }
  }

  async function startRecording() {
    setError(null);
    setNotice(null);
    setPhase("recording");
    try {
      await api.startRecording();
    } catch (err) {
      setError(errorMessage(err));
      setPhase("idle");
    }
  }

  /** Hands-free: open the mic and wait for the learner to talk. */
  const opening = useRef(false);
  const handsFreeRef = useRef(handsFree);
  useEffect(() => {
    handsFreeRef.current = handsFree;
  }, [handsFree]);
  const startListening = useCallback(async () => {
    if (opening.current) return;
    opening.current = true;
    try {
      await api.startRecording(true);
      if (handsFreeRef.current) setPhase("listening");
      else await api.cancelRecording(); // switched off while opening
    } catch (err) {
      // Don't retry in a loop (e.g. no voice detection model): switch off.
      setError(errorMessage(err));
      onHandsFreeChange(false);
    } finally {
      opening.current = false;
    }
  }, [onHandsFreeChange]);

  // Re-open the mic whenever hands-free is on and nothing else is going on.
  // (From a timer so the effect itself sets no state.)
  useEffect(() => {
    if (!handsFree || phase !== "idle") return;
    const timer = setTimeout(() => void startListening(), 50);
    return () => clearTimeout(timer);
  }, [handsFree, phase, startListening]);

  // Switching hands-free off while the mic waits closes it.
  useEffect(() => {
    if (!handsFree && phaseRef.current === "listening") {
      void api.cancelRecording().catch(() => {});
      setPhase("idle");
    }
  }, [handsFree]);

  async function stopRecording() {
    setPhase("transcribing");
    try {
      const reply = await api.stopRecording(sessionId, onTurnEvent);
      if (reply) onTurnDone();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      finishTurn();
    }
  }

  // Hands-free: voice detection says when the learner starts and stops.
  const stopRef = useRef(stopRecording);
  useEffect(() => {
    stopRef.current = stopRecording;
  });
  useEffect(() => {
    if (!handsFree) return;
    const unlisten = listen<VadState>("vad://state", (e) => {
      const now = phaseRef.current;
      if (e.payload.speaking && e.payload.bargeIn) setSpeaking(false); // tutor was cut off
      if (e.payload.speaking && now === "listening") setPhase("recording");
      else if (!e.payload.speaking && now === "recording") void stopRef.current();
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, [handsFree]);

  async function cancelRecording(reason: "tooShort" | "aborted") {
    await api.cancelRecording().catch(() => {});
    setPhase("idle");
    if (reason === "tooShort") setNotice("Hold the button (or Space) while you speak.");
  }

  function onKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      void send();
    }
  }

  return (
    <div className="flex h-full min-w-0 flex-1">
      <section className="flex h-full min-w-0 flex-1 flex-col">
        <header className="flex items-center justify-between gap-3 border-b border-slate-200 bg-white px-6 py-3">
          <h2 className="text-sm font-medium text-slate-700">Conversation</h2>
          <div className="flex items-center gap-3">
            <label
              className={`flex cursor-pointer items-center gap-2 rounded-full border px-3 py-1 text-xs font-medium select-none ${
                handsFree
                  ? "border-indigo-300 bg-indigo-50 text-indigo-700"
                  : "border-slate-200 text-slate-600 hover:bg-slate-50"
              }`}
            >
              <input
                type="checkbox"
                checked={handsFree}
                disabled={busy && !handsFree}
                onChange={(e) => onHandsFreeChange(e.target.checked)}
                className="accent-indigo-600"
              />
              Hands-free
            </label>
            {speaking && (
              <button
                type="button"
                onClick={stopSpeaking}
                className="flex items-center gap-1.5 rounded-md bg-slate-800 px-3 py-1 text-xs font-medium text-white hover:bg-slate-700"
              >
                <span aria-hidden className="h-2 w-2 rounded-sm bg-white" />
                Stop speaking
              </button>
            )}
            <span className="font-mono text-xs text-slate-500">{model}</span>
          </div>
        </header>

        <div className="flex-1 overflow-y-auto px-6 py-6">
          <div className="mx-auto flex max-w-2xl flex-col gap-3">
            {messages.length === 0 && !busy && (
              <p className="py-12 text-center text-slate-500">
                {handsFree
                  ? "Say hello! Just start talking, or type below."
                  : "Say hello! Hold the talk button (or Space) and speak, or type below."}
              </p>
            )}
            {messages.map((m) => (
              <Bubble key={m.id} role={m.role} text={m.text} words={words[m.id]} />
            ))}
            {phase === "recording" && <StatusBubble mine text="Listening…" />}
            {phase === "listening" && !speaking && (
              <p className="py-1 text-center text-xs text-slate-400">
                Hands-free: just start talking. Headphones work best, so the mic doesn't hear the
                tutor.
              </p>
            )}
            {phase === "transcribing" && <StatusBubble mine text="Transcribing…" />}
            {streaming !== null && (
              <Bubble role="tutor" text={streaming} pending={streaming.length === 0} />
            )}
            <div ref={bottomRef} />
          </div>
        </div>

        {notice && <p className="mx-6 mb-2 text-center text-sm text-slate-600">{notice}</p>}
        {error && (
          <p className="mx-6 mb-2 rounded-md border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700">
            {error}
          </p>
        )}

        <form onSubmit={send} className="border-t border-slate-200 bg-white px-6 py-4">
          <div className="mx-auto flex max-w-2xl items-end gap-2">
            {handsFree ? (
              <HandsFreeButton
                phase={phase}
                tutorSpeaking={speaking}
                onSendNow={() => void stopRecording()}
              />
            ) : (
              <PushToTalk
                disabled={busy}
                recording={phase === "recording"}
                onStart={() => void startRecording()}
                onStop={() => void stopRecording()}
                onCancel={(reason) => void cancelRecording(reason)}
              />
            )}
            <textarea
              ref={inputRef}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={onKeyDown}
              rows={2}
              maxLength={2000}
              placeholder="…or type in English (Enter to send)"
              className="min-h-[44px] flex-1 resize-none rounded-md border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
            />
            <button
              type="submit"
              disabled={busy || draft.trim().length === 0}
              className="h-11 rounded-md bg-indigo-600 px-4 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              Send
            </button>
          </div>
        </form>
      </section>
      <CorrectionsPanel sessionId={sessionId} messages={messages} />
    </div>
  );
}

function Bubble({
  role,
  text,
  words,
  pending,
}: {
  role: string;
  text: string;
  words?: WordView[];
  pending?: boolean;
}) {
  const mine = role === "user";
  return (
    <div className={`flex ${mine ? "justify-end" : "justify-start"}`}>
      <div
        className={`max-w-[80%] rounded-2xl px-4 py-2 text-[15px] leading-relaxed whitespace-pre-wrap ${
          mine ? "bg-indigo-600 text-white" : "border border-slate-200 bg-white text-slate-900"
        }`}
      >
        {pending ? (
          <span className="animate-pulse text-slate-400">…</span>
        ) : words && words.length > 0 ? (
          <SpokenText words={words} />
        ) : (
          text
        )}
      </div>
    </div>
  );
}

/**
 * Transcribed words, underlined when the recognizer wasn't sure. Hovering a
 * word shows its confidence. (A custom tooltip: the macOS webview Tauri uses
 * doesn't display native `title` tooltips.)
 */
function SpokenText({ words }: { words: WordView[] }) {
  return (
    <span>
      {words.map((w, i) => {
        const pct = Math.round(w.confidence * 100);
        return (
          <span key={i}>
            {i > 0 && " "}
            <span
              aria-label={`${w.text}, ${pct}% confident`}
              className={`group relative cursor-default ${
                w.confidence < 0.5
                  ? "underline decoration-rose-300 decoration-wavy decoration-2"
                  : w.confidence < 0.8
                    ? "underline decoration-amber-300 decoration-dotted decoration-2"
                    : ""
              }`}
            >
              {w.text}
              <span
                role="tooltip"
                className="pointer-events-none absolute bottom-full left-1/2 z-10 mb-1.5 -translate-x-1/2 rounded bg-slate-900 px-2 py-1 text-xs font-medium whitespace-nowrap text-white no-underline opacity-0 shadow transition-opacity group-hover:opacity-100"
              >
                {pct}% confident
              </span>
            </span>
          </span>
        );
      })}
    </span>
  );
}

/**
 * Hands-free mic status. While the learner talks it doubles as "Send now",
 * for when background noise keeps the turn from ending on its own.
 */
function HandsFreeButton({
  phase,
  tutorSpeaking,
  onSendNow,
}: {
  phase: Phase;
  tutorSpeaking: boolean;
  onSendNow: () => void;
}) {
  const [level, setLevel] = useState(0);
  const open = phase === "listening" || phase === "recording";
  useEffect(() => {
    if (!open) return;
    const unlisten = listen<{ level: number }>("audio://level", (e) => setLevel(e.payload.level));
    return () => {
      setLevel(0);
      void unlisten.then((off) => off());
    };
  }, [open]);

  const label =
    phase === "recording"
      ? "Send now"
      : phase === "listening"
        ? tutorSpeaking
          ? "Tutor speaking…"
          : "Listening…"
        : phase === "transcribing"
          ? "Transcribing…"
          : "Thinking…";
  return (
    <button
      type="button"
      onClick={onSendNow}
      disabled={phase !== "recording"}
      className={`relative flex h-11 w-36 shrink-0 items-center justify-center gap-2 overflow-hidden rounded-md px-4 text-sm font-medium text-white select-none ${
        phase === "recording" ? "bg-rose-600 hover:bg-rose-500" : "bg-indigo-600"
      } ${open ? "" : "opacity-60"}`}
    >
      {open && !tutorSpeaking && (
        <span
          aria-hidden
          className="absolute inset-y-0 left-0 bg-white/25 transition-[width] duration-75"
          style={{ width: `${Math.min(100, level * 400)}%` }}
        />
      )}
      <span className="relative">{label}</span>
    </button>
  );
}

function StatusBubble({ text, mine }: { text: string; mine?: boolean }) {
  return (
    <div className={`flex ${mine ? "justify-end" : "justify-start"}`}>
      <div className="animate-pulse rounded-2xl bg-indigo-100 px-4 py-2 text-sm text-indigo-700">
        {text}
      </div>
    </div>
  );
}
