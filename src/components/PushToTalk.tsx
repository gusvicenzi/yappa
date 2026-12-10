import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { useMessages } from "../i18n";
import type { VadState } from "../lib/ipc";

/** Recordings shorter than this are treated as accidental taps. */
const MIN_HOLD_MS = 350;

interface Props {
  disabled: boolean;
  recording: boolean;
  onStart: () => void;
  onStop: () => void;
  onCancel: (reason: "tooShort" | "aborted") => void;
}

/**
 * Hold-to-talk: press and hold the button, or hold Space while the text box
 * isn't focused and no dialog is open. Releasing sends; a very short tap or losing window focus
 * cancels.
 */
export function PushToTalk({ disabled, recording, onStart, onStop, onCancel }: Props) {
  const t = useMessages().pushToTalk;
  const [level, setLevel] = useState(0);
  /** Voice detection heard speech (only when its model is installed). */
  const [speaking, setSpeaking] = useState(false);
  const pressedAt = useRef<number | null>(null);

  // Keep the latest callbacks in a ref so the key listeners below don't
  // need to re-subscribe on every render.
  const handlers = useRef({ disabled, onStart, onStop, onCancel });
  useEffect(() => {
    handlers.current = { disabled, onStart, onStop, onCancel };
  });

  useEffect(() => {
    if (!recording) return;
    const unlisten = listen<{ level: number }>("audio://level", (e) => setLevel(e.payload.level));
    const unlistenVad = listen<VadState>("vad://state", (e) => setSpeaking(e.payload.speaking));
    return () => {
      setLevel(0);
      setSpeaking(false);
      void unlisten.then((off) => off());
      void unlistenVad.then((off) => off());
    };
  }, [recording]);

  // These only touch refs, so they are stable for the component's lifetime.
  const press = useCallback(() => {
    if (handlers.current.disabled || pressedAt.current !== null) return;
    pressedAt.current = Date.now();
    handlers.current.onStart();
  }, []);

  const release = useCallback(() => {
    if (pressedAt.current === null) return;
    const held = Date.now() - pressedAt.current;
    pressedAt.current = null;
    if (held < MIN_HOLD_MS) handlers.current.onCancel("tooShort");
    else handlers.current.onStop();
  }, []);

  const abort = useCallback(() => {
    if (pressedAt.current === null) return;
    pressedAt.current = null;
    handlers.current.onCancel("aborted");
  }, []);

  useEffect(() => {
    const typing = (t: EventTarget | null) =>
      t instanceof HTMLElement &&
      (t.tagName === "TEXTAREA" || t.tagName === "INPUT" || t.isContentEditable);

    // Over the chat (Settings, the tutorial…), Space presses the dialog's buttons.
    const dialogOpen = () => document.querySelector('[aria-modal="true"], dialog[open]') !== null;

    function keyDown(e: KeyboardEvent) {
      if (e.code !== "Space" || e.repeat || typing(e.target) || dialogOpen()) return;
      e.preventDefault();
      press();
    }
    function keyUp(e: KeyboardEvent) {
      // Not holding: leave the key alone. Holding: release, even if a dialog
      // opened meanwhile.
      if (e.code !== "Space" || typing(e.target) || pressedAt.current === null) return;
      e.preventDefault();
      release();
    }
    window.addEventListener("keydown", keyDown);
    window.addEventListener("keyup", keyUp);
    window.addEventListener("blur", abort);
    return () => {
      window.removeEventListener("keydown", keyDown);
      window.removeEventListener("keyup", keyUp);
      window.removeEventListener("blur", abort);
    };
  }, [press, release, abort]);

  return (
    <button
      type="button"
      disabled={disabled && !recording}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        press();
      }}
      onPointerUp={release}
      onPointerCancel={release}
      aria-pressed={recording}
      title={t.tip}
      className={`relative flex h-11 shrink-0 items-center gap-2 overflow-hidden rounded-md px-4 text-sm font-medium select-none disabled:opacity-50 ${
        recording ? "bg-rose-600 text-white" : "bg-slate-800 text-white hover:bg-slate-700"
      }`}
    >
      {recording && (
        <span
          aria-hidden
          className="absolute inset-y-0 left-0 bg-rose-400/60 transition-[width] duration-75"
          style={{ width: `${Math.min(100, level * 400)}%` }}
        />
      )}
      {recording && (
        <span
          aria-hidden
          className={`relative h-2 w-2 rounded-full transition-colors ${
            speaking ? "bg-white" : "bg-rose-300/50"
          }`}
        />
      )}
      <span className="relative">{recording ? (speaking ? t.hearing : t.listening) : t.hold}</span>
    </button>
  );
}
