import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import {
  api,
  errorMessage,
  type DownloadProgress,
  type ModelKind,
  type ModelStatus,
} from "../lib/ipc";

interface Props {
  /** Which catalog models to list (default: Whisper speech models). */
  kind?: ModelKind;
  selected: string;
  onSelect: (id: string) => void;
}

/** Model list of one kind: pick an installed model, or accept a license and download one. */
export function SpeechModelPicker({ kind = "stt", selected, onSelect }: Props) {
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [licenseFor, setLicenseFor] = useState<ModelStatus | null>(null);
  const [progress, setProgress] = useState<DownloadProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(
    () =>
      api
        .listModels()
        .then((m) => setModels(m.filter((x) => x.kind === kind)))
        .catch((e: unknown) => setError(errorMessage(e))),
    [kind],
  );

  useEffect(() => {
    void refresh();
    const unlisten = listen<DownloadProgress>("models://progress", (e) => setProgress(e.payload));
    return () => {
      void unlisten.then((off) => off());
    };
  }, [refresh]);

  async function download(model: ModelStatus) {
    setLicenseFor(null);
    setError(null);
    setProgress({ id: model.id, downloaded: 0, total: model.sizeBytes });
    try {
      await api.downloadModel(model.id, true);
      await refresh();
      onSelect(model.id);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setProgress(null);
    }
  }

  function choose(model: ModelStatus) {
    if (progress) return;
    if (model.installed) onSelect(model.id);
    else setLicenseFor(model);
  }

  return (
    <div className="space-y-2">
      <ul className="divide-y divide-slate-100 rounded-md border border-slate-200">
        {models.map((m) => {
          const downloading = progress?.id === m.id;
          return (
            <li key={m.id}>
              <button
                type="button"
                onClick={() => choose(m)}
                disabled={!!progress}
                className={`flex w-full items-start gap-3 px-3 py-2 text-left text-sm disabled:cursor-default ${
                  m.id === selected ? "bg-indigo-50" : "hover:bg-slate-50"
                }`}
              >
                <span
                  aria-hidden
                  className={`mt-1 h-3 w-3 shrink-0 rounded-full border ${
                    m.id === selected && m.installed
                      ? "border-indigo-600 bg-indigo-600"
                      : "border-slate-400"
                  }`}
                />
                <span className="flex-1">
                  <span className="font-medium">{m.name}</span>{" "}
                  <span className="text-slate-500">· {formatMb(m.sizeBytes)}</span>
                  <span className="block text-xs text-slate-500">{m.description}</span>
                  {downloading && progress && (
                    <span className="mt-1 block h-1.5 overflow-hidden rounded bg-slate-200">
                      <span
                        className="block h-full bg-indigo-600 transition-all"
                        style={{ width: `${(100 * progress.downloaded) / progress.total}%` }}
                      />
                    </span>
                  )}
                </span>
                <span className="shrink-0 text-xs text-slate-500">
                  {downloading
                    ? `${Math.round((100 * (progress?.downloaded ?? 0)) / (progress?.total || 1))}%`
                    : m.installed
                      ? "Installed"
                      : "Download"}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
      {kind === "stt" &&
        models.length > 0 &&
        !models.some((m) => m.id === selected && m.installed) && (
          <p className="text-xs text-amber-700">
            Download a speech model to use the microphone. Text chat works without one.
          </p>
        )}
      {error && <p className="text-sm text-red-700">{error}</p>}

      {licenseFor && (
        <LicenseDialog
          model={licenseFor}
          onAccept={() => void download(licenseFor)}
          onCancel={() => setLicenseFor(null)}
        />
      )}
    </div>
  );
}

function LicenseDialog({
  model,
  onAccept,
  onCancel,
}: {
  model: ModelStatus;
  onAccept: () => void;
  onCancel: () => void;
}) {
  return (
    <div className="fixed inset-0 z-20 flex items-center justify-center bg-slate-900/40 p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="license-title"
        className="w-full max-w-md space-y-4 rounded-xl bg-white p-6 shadow-xl"
      >
        <h3 id="license-title" className="text-base font-semibold">
          Download {model.name}?
        </h3>
        <p className="text-sm text-slate-600">
          {formatMb(model.sizeBytes)} will be downloaded and stored on this Mac.
        </p>
        <div className="space-y-1 rounded-md bg-slate-50 p-3 text-sm">
          <p className="font-medium">{model.license.name}</p>
          <p className="text-slate-600">{model.license.summary}</p>
          <p className="font-mono text-xs break-all text-slate-500 select-all">
            {model.license.url}
          </p>
        </div>
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            className="rounded-md px-3 py-2 text-sm text-slate-700 hover:bg-slate-100"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={onAccept}
            className="rounded-md bg-indigo-600 px-3 py-2 text-sm font-medium text-white hover:bg-indigo-500"
          >
            Accept license and download
          </button>
        </div>
      </div>
    </div>
  );
}

function formatMb(bytes: number): string {
  const mb = bytes / 1_000_000;
  return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
}
