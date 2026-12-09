import { useCallback, useEffect, useState } from "react";
import { useMessages } from "../i18n";
import { api, errorMessage, type InputDevice, type Settings } from "../lib/ipc";

interface Props {
  settings: Settings;
  onSave: (audio: Settings["audio"]) => Promise<void>;
}

/** Which microphone to record from. */
export function MicrophoneSettings({ settings, onSave }: Props) {
  const m = useMessages();
  const t = m.microphone;
  const [devices, setDevices] = useState<InputDevice[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const chosen = settings.audio.inputDevice;

  const load = useCallback(() => {
    return api
      .listInputDevices()
      .then((d) => {
        setDevices(d);
        setError(null);
      })
      .catch((e: unknown) => setError(errorMessage(e)));
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const systemDefault = devices?.find((d) => d.isDefault);
  const missing = chosen !== null && devices !== null && !devices.some((d) => d.id === chosen);
  const active = devices?.find((d) => d.id === chosen) ?? (chosen === null ? systemDefault : null);

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between">
        <label htmlFor="mic" className="text-sm font-medium">
          {t.label}
        </label>
        <button
          type="button"
          onClick={() => void load()}
          className="text-xs text-indigo-600 hover:underline"
        >
          {m.common.refresh}
        </button>
      </div>
      {error ? (
        <p className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800">
          {error}
        </p>
      ) : devices === null ? (
        <p className="text-sm text-slate-500">{t.loading}</p>
      ) : (
        <select
          id="mic"
          value={chosen ?? ""}
          onChange={(e) => void onSave({ ...settings.audio, inputDevice: e.target.value || null })}
          className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
        >
          <option value="">{t.systemDefault(systemDefault?.name ?? null)}</option>
          {devices.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
              {d.bluetooth ? t.bluetooth : ""}
            </option>
          ))}
          {missing && <option value={chosen}>{t.disconnected}</option>}
        </select>
      )}
      {active?.bluetooth && <p className="text-xs text-slate-500">{t.bluetoothNote}</p>}
    </div>
  );
}
