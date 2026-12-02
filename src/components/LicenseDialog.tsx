import { formatBytes } from "../lib/format";
import type { ModelStatus } from "../lib/ipc";

/** License shown before any model download; nothing downloads without "Accept". */
export function LicenseDialog({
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
          {formatBytes(model.sizeBytes)} will be downloaded and stored on this Mac.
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
