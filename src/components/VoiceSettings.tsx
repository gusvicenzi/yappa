import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { api, errorMessage, type Settings, type TtsInfo } from "../lib/ipc";

interface Props {
  settings: Settings;
  onSave: (tts: Settings["tts"]) => Promise<void>;
}

/** Tutor voice: auto-speak, voice picker, and speed (only if supported). */
export function VoiceSettings({ settings, onSave }: Props) {
  const [info, setInfo] = useState<TtsInfo | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  /** The voice preview was started here and hasn't finished yet. */
  const [previewing, setPreviewingState] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  /** Audio for the current preview has started playing. Starting a preview
   * first stops any reply that is playing, which emits `playing: false`;
   * only a `false` after a `true` means the preview finished. */
  const heardRef = useRef(false);
  /** Mirrors `previewing` for the event listeners below. */
  const previewingRef = useRef(false);
  const tts = settings.tts;

  useEffect(() => {
    api
      .getTtsInfo()
      .then(setInfo)
      .catch((e: unknown) => setLoadError(errorMessage(e)));
  }, []);

  useEffect(() => {
    const offState = listen<{ playing: boolean }>("tts://state", (e) => {
      if (!previewingRef.current) return;
      if (e.payload.playing) {
        heardRef.current = true;
      } else if (heardRef.current) {
        heardRef.current = false;
        setPreviewing(false);
      }
    });
    const offError = listen<{ message: string }>("tts://error", (e) => {
      if (!previewingRef.current) return;
      heardRef.current = false;
      setPreviewing(false);
      setPreviewError(e.payload.message);
    });
    return () => {
      void offState.then((off) => off());
      void offError.then((off) => off());
    };
  }, []);

  function setPreviewing(on: boolean) {
    previewingRef.current = on;
    setPreviewingState(on);
  }

  function stopPreview() {
    heardRef.current = false;
    setPreviewing(false);
    void api.stopPlayback();
  }

  function togglePreview() {
    setPreviewError(null);
    if (previewing) {
      stopPreview();
      return;
    }
    heardRef.current = false;
    setPreviewing(true);
    api.previewVoice(tts.voice).catch((e: unknown) => {
      setPreviewing(false);
      setPreviewError(errorMessage(e));
    });
  }

  const error = loadError ?? info?.error ?? null;

  return (
    <div className="space-y-3">
      <label className="flex items-center gap-2 text-sm">
        <input
          type="checkbox"
          checked={tts.autoSpeak}
          onChange={(e) => void onSave({ ...tts, autoSpeak: e.target.checked })}
          className="h-4 w-4 rounded border-slate-300"
        />
        Speak the tutor's replies out loud
      </label>

      {error ? (
        <p className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800">
          {error}
        </p>
      ) : info === null ? (
        <p className="text-sm text-slate-500">Loading voices…</p>
      ) : (
        <div className="grid grid-cols-2 gap-4">
          <div className="space-y-1">
            <label htmlFor="voice" className="text-sm font-medium">
              Voice
            </label>
            <div className="flex gap-2">
              <select
                id="voice"
                value={tts.voice ?? ""}
                onChange={(e) => {
                  if (previewing) stopPreview();
                  void onSave({ ...tts, voice: e.target.value || null });
                }}
                className="min-w-0 flex-1 rounded-md border border-slate-300 px-3 py-2 text-sm"
              >
                <option value="">Default</option>
                {info.voices.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.name}
                  </option>
                ))}
              </select>
              <button
                type="button"
                onClick={togglePreview}
                aria-label={previewing ? "Stop voice preview" : "Play voice preview"}
                title={previewing ? "Stop" : "Hear this voice"}
                className="w-9 shrink-0 rounded-md border border-slate-300 text-sm hover:bg-slate-50"
              >
                {previewing ? "■" : "▶"}
              </button>
            </div>
          </div>
          {info.speed && (
            <div className="space-y-1">
              <label htmlFor="speed" className="text-sm font-medium">
                Speed · {tts.speed.toFixed(1)}×
              </label>
              <input
                id="speed"
                type="range"
                min={0.6}
                max={1.4}
                step={0.1}
                value={tts.speed}
                onChange={(e) => void onSave({ ...tts, speed: Number(e.target.value) })}
                className="w-full"
              />
            </div>
          )}
        </div>
      )}
      {previewError && !error && (
        <p className="text-sm text-amber-800">Couldn't play the preview: {previewError}</p>
      )}
      {info && !info.speed && !error && (
        <p className="text-xs text-slate-500">This voice engine doesn't support speed changes.</p>
      )}
    </div>
  );
}
