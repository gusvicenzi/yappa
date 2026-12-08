import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Correction } from "../lib/ipc";
import { CorrectionCard } from "./CorrectionsPanel";
import { Flag } from "./flags/Flag";
import { ReplayIcon, TranslateIcon } from "./icons";

interface Props {
  /** A tutor model is chosen, so a conversation can start. */
  hasModel: boolean;
  /** Reopened from Settings: the last button only closes it. */
  replay: boolean;
  /** Skipped, or done with a replay. */
  onClose: () => void;
  /** The last button on the first showing: talk, or choose a model. */
  onStart: () => void;
}

const SAMPLE_CORRECTION: Correction = {
  id: "tutorial",
  messageId: "tutorial",
  kind: "grammar",
  original: "I go to the beach yesterday",
  suggestion: "I went to the beach yesterday",
  explanation: "“Yesterday” is in the past, so use “went”.",
  severity: 2,
  patternKey: null,
  createdAt: "",
};

const SLIDES: { title: string; example: ReactNode; points: ReactNode[] }[] = [
  {
    title: "Talk with your tutor",
    example: (
      <div className="flex flex-wrap items-center justify-center gap-3 text-sm text-slate-500">
        <span className="flex h-11 items-center rounded-md bg-slate-800 px-4 font-medium text-white">
          Hold to talk
        </span>
        or
        <kbd className="rounded-md border border-b-2 border-slate-300 bg-white px-8 py-1.5 font-sans text-xs text-slate-600">
          Space
        </kbd>
        or
        <span className="rounded-full border border-indigo-300 bg-indigo-50 px-3 py-1 text-xs font-medium text-indigo-700">
          ✓ Hands-free
        </span>
      </div>
    ),
    points: [
      <>
        <b>Hold the button or Space</b> while you speak, then let go to send. You can also type.
      </>,
      <>
        <b>Hands-free</b> listens by itself, so you just talk. It needs the voice detection model
        from Settings → Models.
      </>,
    ],
  },
  {
    title: "Didn't catch that?",
    example: (
      <div className="flex items-end justify-center gap-1.5">
        <div className="rounded-2xl border border-slate-200 bg-white px-4 py-2 text-[15px]">
          ¡Hola! ¿Qué <span className="rounded bg-indigo-100 text-indigo-800">hiciste</span> el fin
          de semana?
          <p className="mt-1.5 border-t border-slate-200 pt-1.5 text-sm text-slate-500">
            Hi! What did you do at the weekend?
          </p>
        </div>
        <span className="mb-1 flex h-7 shrink-0 items-center rounded-full border border-indigo-300 bg-indigo-50 px-2 text-indigo-700">
          <TranslateIcon />
        </span>
        <span className="mb-1 flex h-7 shrink-0 items-center gap-1 rounded-full border border-slate-200 bg-white px-2 text-xs text-slate-500">
          <ReplayIcon />
          0.75×
        </span>
      </div>
    ),
    points: [
      <>
        <b>Replay</b> any tutor message. Press it again to hear it slowly.
      </>,
      <>
        <b>Translate</b> a message into your native language, or <b>click a word</b> to see what it
        means.
      </>,
    ],
  },
  {
    title: "Learn from your mistakes",
    example: (
      <ul className="mx-auto max-w-sm rounded-lg bg-white">
        <CorrectionCard correction={SAMPLE_CORRECTION} />
      </ul>
    ),
    points: [
      <>
        The tutor never stops you to correct you. Corrections show up in <b>Feedback</b>, beside the
        chat. If you can't see it, make the window wider.
      </>,
      <>
        An{" "}
        <span className="underline decoration-amber-300 decoration-dotted decoration-2">
          underlined word
        </span>{" "}
        in your message is one Yappa wasn't sure it heard right.
      </>,
    ],
  },
  {
    title: "Keep going",
    example: (
      <div className="mx-auto w-56 space-y-1 rounded-lg border border-slate-200 bg-white p-2 text-sm">
        <div className="flex items-center gap-2 rounded-md bg-indigo-50 px-2 py-1.5 font-medium text-indigo-900">
          <Flag flag="es" code="es" />
          Spanish
          <span className="ml-auto text-lg leading-5 text-indigo-700">+</span>
        </div>
        <p className="px-2 py-1 text-slate-600">+ Add a language</p>
        <p className="border-t border-slate-200 px-2 pt-2 pb-1 font-medium text-slate-700">
          Progress
        </p>
      </div>
    ),
    points: [
      <>
        Press <b>+</b> beside a language for a new conversation. The tutor writes a summary of the
        one you leave.
      </>,
      <>
        <b>Progress</b> shows the mistakes you repeat and the words you use.
      </>,
    ],
  },
];

/**
 * How Yappa works, in four slides. Opens once after the setup wizard, and
 * again from Settings → General. The examples are drawings, not the real
 * controls, which only exist inside a conversation.
 */
export function Tutorial({ hasModel, replay, onClose, onStart }: Props) {
  const [index, setIndex] = useState(0);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const nextRef = useRef<HTMLButtonElement>(null);

  // `showModal` keeps focus inside and makes the app behind it inert.
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    dialog.showModal();
    nextRef.current?.focus();
    return () => dialog.close();
  }, []);

  // Reopened over a conversation, Space would reach hold-to-talk's listener on
  // `window` and record. Capture runs first; buttons still react to Space.
  useEffect(() => {
    const block = (e: KeyboardEvent) => e.code === "Space" && e.stopImmediatePropagation();
    window.addEventListener("keydown", block, true);
    window.addEventListener("keyup", block, true);
    return () => {
      window.removeEventListener("keydown", block, true);
      window.removeEventListener("keyup", block, true);
    };
  }, []);

  const slide = SLIDES[index];
  const last = index === SLIDES.length - 1;

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby="tutorial-title"
      // Esc. A click outside does nothing, so it can't be lost by accident.
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      className="m-auto w-[calc(100%-2rem)] max-w-lg rounded-xl bg-white text-slate-900 shadow-xl backdrop:bg-slate-900/30"
    >
      <div className="flex max-h-[90vh] flex-col">
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-6 pb-4">
          <div aria-live="polite">
            <p className="text-xs font-medium tracking-wide text-indigo-700 uppercase">
              How Yappa works · {index + 1} of {SLIDES.length}
            </p>
            <h2 id="tutorial-title" className="text-lg font-semibold">
              {slide.title}
            </h2>
          </div>
          <div
            aria-hidden
            className="flex min-h-40 flex-col justify-center rounded-lg bg-slate-50 p-4 select-none"
          >
            {slide.example}
          </div>
          <ul className="min-h-28 space-y-3 text-sm leading-relaxed text-slate-700">
            {slide.points.map((point, i) => (
              <li key={i}>{point}</li>
            ))}
          </ul>
        </div>

        <div className="space-y-3 border-t border-slate-100 px-6 py-4">
          <div className="flex items-center justify-between gap-2">
            {/* Nothing to skip on the last slide of a replay: "Done" closes it. */}
            <button
              type="button"
              onClick={onClose}
              className={`rounded-md px-3 py-2 text-sm text-slate-600 hover:bg-slate-100 ${
                replay && last ? "invisible" : ""
              }`}
            >
              {last ? "Close" : "Skip tutorial"}
            </button>
            <div aria-hidden className="flex gap-1.5">
              {SLIDES.map((s, i) => (
                <span
                  key={s.title}
                  className={`h-1.5 w-1.5 rounded-full ${i === index ? "bg-indigo-600" : "bg-slate-300"}`}
                />
              ))}
            </div>
            <div className="flex gap-2">
              {index > 0 && (
                <button
                  type="button"
                  onClick={() => setIndex(index - 1)}
                  className="rounded-md px-3 py-2 text-sm text-slate-700 hover:bg-slate-100"
                >
                  Back
                </button>
              )}
              <button
                ref={nextRef}
                type="button"
                onClick={() => {
                  if (!last) setIndex(index + 1);
                  else if (replay) onClose();
                  else onStart();
                }}
                className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500"
              >
                {!last
                  ? "Next"
                  : replay
                    ? "Done"
                    : hasModel
                      ? "Start a conversation"
                      : "Choose a tutor model"}
              </button>
            </div>
          </div>
          {!replay && (
            <p className="text-center text-xs text-slate-500">
              You can see this again in Settings → General.
            </p>
          )}
        </div>
      </div>
    </dialog>
  );
}
