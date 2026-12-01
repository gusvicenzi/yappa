import { useEffect, useState } from "react";
import { api, errorMessage, type Settings, type TtsInfo } from "../lib/ipc";

interface Props {
  settings: Settings;
  onSave: (tts: Settings["tts"]) => Promise<void>;
}

/** Tutor voice: auto-speak, voice picker, and speed (only if supported). */
export function VoiceSettings({ settings, onSave }: Props) {
  const [info, setInfo] = useState<TtsInfo | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const tts = settings.tts;

  useEffect(() => {
    api
      .getTtsInfo()
      .then(setInfo)
      .catch((e: unknown) => setLoadError(errorMessage(e)));
  }, []);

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
            <select
              id="voice"
              value={tts.voice ?? ""}
              onChange={(e) => void onSave({ ...tts, voice: e.target.value || null })}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
            >
              <option value="">Default</option>
              {info.voices.map((v) => (
                <option key={v.id} value={v.id}>
                  {v.name}
                </option>
              ))}
            </select>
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
      {info && !info.speed && !error && (
        <p className="text-xs text-slate-500">This voice engine doesn't support speed changes.</p>
      )}
    </div>
  );
}
