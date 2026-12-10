import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { locale, useMessages } from "../i18n";
import { licenseSummary, modelDescription } from "../i18n/catalog";
import { formatBytes } from "../lib/format";
import {
  api,
  errorMessage,
  type DownloadProgress,
  type ModelInfo,
  type ModelStatus,
  type ModelsOverview,
  type Settings,
} from "../lib/ipc";
import { languageView, supportsLanguage, type LanguageView } from "../lib/languages";
import { toast } from "../lib/toast";
import { LicenseDialog } from "./LicenseDialog";

/**
 * Model manager: Yappa's downloaded models, disk usage, and Ollama's tutor
 * models. Speech models are labeled for the active `language`.
 */
export function ModelsPage({
  settings,
  language,
}: {
  settings: Settings;
  language: LanguageView | null;
}) {
  const t = useMessages().models;
  const [overview, setOverview] = useState<ModelsOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<DownloadProgress | null>(null);
  const [licenseFor, setLicenseFor] = useState<ModelStatus | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);

  /** Language names keyed by the speech model they use. */
  const [usedBy, setUsedBy] = useState<Map<string, string[]>>(new Map());

  const refresh = useCallback(
    () =>
      Promise.all([api.getModelsOverview(), api.listSpeechModelsByLang(), api.listLanguages()])
        .then(([o, byLang, supported]) => {
          setOverview(o);
          const used = new Map<string, string[]>();
          for (const l of byLang) {
            const name = languageView(supported, l.targetLang).inSentence;
            used.set(l.modelId, [...(used.get(l.modelId) ?? []), name]);
          }
          setUsedBy(used);
        })
        .catch((e: unknown) => setError(errorMessage(e))),
    [],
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
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setProgress(null);
      await refresh();
    }
  }

  async function remove(model: ModelStatus) {
    setConfirmDelete(null);
    setError(null);
    try {
      await api.deleteModel(model.id);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    await refresh();
  }

  /** Why Yappa needs this model right now, if it does. */
  function usage(m: ModelStatus): string | null {
    const languages = m.kind === "stt" ? usedBy.get(m.id) : undefined;
    if (languages) {
      const list = new Intl.ListFormat(locale(), { type: "conjunction" }).format(languages);
      return t.usedFor(list);
    }
    if (m.kind === "vad" && settings.vad.handsFree) return t.handsFreeNeeds;
    return null;
  }

  const kinds = [...new Set(overview?.models.map((m) => m.kind) ?? [])];
  const installed = overview?.models.filter((m) => m.installed) ?? [];

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="mx-auto flex max-w-3xl flex-col gap-8 px-6 py-8">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">{t.title}</h1>
          <p className="mt-1 text-sm text-slate-600">
            {t.intro}
            {language && t.markedFor(language.inSentence)}
          </p>
        </div>

        {error && (
          <p className="rounded-md border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700">
            {error}
          </p>
        )}

        {!overview ? (
          !error && <p className="text-sm text-slate-500">{t.loading}</p>
        ) : (
          <>
            <div className="rounded-lg border border-slate-200 bg-white px-4 py-3">
              <p className="text-xs font-medium tracking-wide text-slate-500 uppercase">
                {t.diskUsed}
              </p>
              <p className="text-2xl font-semibold">{formatBytes(overview.diskBytes)}</p>
              <p className="mt-1 text-xs text-slate-500">
                {installed.length === 0
                  ? t.noneDownloaded
                  : t.downloaded(installed.length, overview.models.length)}{" "}
                {t.storedIn(
                  <span className="font-mono break-all select-all">{overview.modelsDir}</span>,
                )}
              </p>
            </div>

            {kinds.map((kind) => (
              <section key={kind} className="space-y-2">
                <h2 className="text-sm font-medium tracking-wide text-slate-500 uppercase">
                  {t.kinds[kind]}
                </h2>
                <ul className="divide-y divide-slate-100 rounded-lg border border-slate-200 bg-white">
                  {overview.models
                    .filter((m) => m.kind === kind)
                    .map((m) => (
                      <ModelRow
                        key={m.id}
                        model={m}
                        inUse={usage(m) !== null && m.installed}
                        unsupported={
                          language && m.kind === "stt" && !supportsLanguage(m, language.code)
                            ? t.notFor(language.inSentence)
                            : null
                        }
                        progress={progress?.id === m.id ? progress : null}
                        busy={!!progress}
                        confirming={confirmDelete === m.id}
                        warning={usage(m)}
                        onDownload={() => setLicenseFor(m)}
                        onDelete={() => setConfirmDelete(m.id)}
                        onConfirmDelete={() => void remove(m)}
                        onCancelDelete={() => setConfirmDelete(null)}
                      />
                    ))}
                </ul>
              </section>
            ))}
          </>
        )}

        {/* Reloads when the Ollama address changes. */}
        <OllamaModels key={settings.llm.ollamaUrl} selected={settings.llm.model} />
      </div>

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

function ModelRow({
  model: m,
  inUse,
  unsupported,
  progress,
  busy,
  confirming,
  warning,
  onDownload,
  onDelete,
  onConfirmDelete,
  onCancelDelete,
}: {
  model: ModelStatus;
  inUse: boolean;
  /** Label when the model can't handle the active language. */
  unsupported: string | null;
  progress: DownloadProgress | null;
  busy: boolean;
  confirming: boolean;
  warning: string | null;
  onDownload: () => void;
  onDelete: () => void;
  onConfirmDelete: () => void;
  onCancelDelete: () => void;
}) {
  const t = useMessages().models;
  const pct = progress ? Math.round((100 * progress.downloaded) / (progress.total || 1)) : 0;
  return (
    <li className="px-4 py-3 text-sm">
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <p>
            <span className="font-medium">{m.name}</span>{" "}
            <span className="text-slate-500">· {formatBytes(m.sizeBytes)}</span>
            {inUse && (
              <span className="ml-2 rounded-full bg-indigo-100 px-2 py-0.5 text-xs text-indigo-800">
                {t.inUse}
              </span>
            )}
            {unsupported && (
              <span className="ml-2 rounded-full bg-slate-100 px-2 py-0.5 text-xs text-slate-600">
                {unsupported}
              </span>
            )}
          </p>
          <p className="text-xs text-slate-600">{modelDescription(m)}</p>
          <details className="mt-1 text-xs text-slate-500">
            <summary className="cursor-pointer">
              {m.license.name}
              {m.installedAt && t.downloadedOn(formatDate(m.installedAt))}
            </summary>
            <p className="mt-1">{licenseSummary(m.license)}</p>
            <p className="font-mono break-all select-all">{m.license.url}</p>
          </details>
          {progress && (
            <span className="mt-2 block h-1.5 overflow-hidden rounded bg-slate-200">
              <span
                className="block h-full bg-indigo-600 transition-all"
                style={{ width: `${pct}%` }}
              />
            </span>
          )}
        </div>
        <div className="shrink-0">
          {progress ? (
            <span className="text-xs text-slate-500">{pct}%</span>
          ) : m.installed ? (
            !confirming && (
              <button
                type="button"
                onClick={onDelete}
                disabled={busy}
                className="rounded-md px-3 py-1.5 text-sm text-red-700 hover:bg-red-50 disabled:opacity-50"
              >
                {t.delete}
              </button>
            )
          ) : (
            <button
              type="button"
              onClick={onDownload}
              disabled={busy}
              className="rounded-md border border-slate-300 px-3 py-1.5 text-sm hover:bg-slate-50 disabled:opacity-50"
            >
              {t.download}
            </button>
          )}
        </div>
      </div>
      {confirming && (
        <div className="mt-2 flex flex-wrap items-center gap-2 rounded-md bg-red-50 px-3 py-2 text-xs text-red-900">
          <span className="flex-1">
            {t.confirmDelete(m.name, formatBytes(m.sizeBytes))}
            {warning && ` ${warning}`}
          </span>
          <button
            type="button"
            onClick={onCancelDelete}
            className="rounded-md px-2 py-1 text-slate-700 hover:bg-white"
          >
            {t.cancel}
          </button>
          <button
            type="button"
            onClick={onConfirmDelete}
            className="rounded-md bg-red-600 px-2 py-1 font-medium text-white hover:bg-red-500"
          >
            {t.delete}
          </button>
        </div>
      )}
    </li>
  );
}

/** Tutor models live in Ollama, which downloads and deletes them itself. */
function OllamaModels({ selected }: { selected: string | null }) {
  const m = useMessages();
  const t = m.models;
  const [models, setModels] = useState<ModelInfo[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(
    () =>
      api
        .listLlmModels()
        .then((m) => {
          setModels(m);
          setError(null);
        })
        .catch((e: unknown) => setError(errorMessage(e))),
    [],
  );

  useEffect(() => {
    void load();
  }, [load]);

  const total = models?.reduce((sum, model) => sum + (model.sizeBytes ?? 0), 0) ?? 0;

  return (
    <section className="space-y-2">
      <h2 className="text-sm font-medium tracking-wide text-slate-500 uppercase">
        {t.tutorModels}
      </h2>
      {error ? (
        <div className="flex items-center gap-3 rounded-lg border border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-900">
          <span className="flex-1">{t.ollamaUnreachable}</span>
          <button
            type="button"
            onClick={() => void load()}
            className="rounded-md border border-amber-300 bg-white px-3 py-1 hover:bg-amber-100"
          >
            {m.common.retry}
          </button>
        </div>
      ) : !models ? (
        <p className="text-sm text-slate-500">{t.loading}</p>
      ) : models.length === 0 ? (
        <p className="rounded-lg border border-dashed border-slate-300 px-4 py-6 text-center text-sm text-slate-500">
          {t.noTutorModels(<code className="font-mono">{"ollama pull <model>"}</code>)}
        </p>
      ) : (
        <>
          <ul className="divide-y divide-slate-100 rounded-lg border border-slate-200 bg-white">
            {models.map((model) => (
              <li key={model.name} className="flex items-center gap-4 px-4 py-3 text-sm">
                <span className="min-w-0 flex-1">
                  <span className="font-medium">{model.name}</span>
                  {model.parameterSize && (
                    <span className="text-slate-500">{t.parameters(model.parameterSize)}</span>
                  )}
                  {model.name === selected && (
                    <span className="ml-2 rounded-full bg-indigo-100 px-2 py-0.5 text-xs text-indigo-800">
                      {t.inUse}
                    </span>
                  )}
                </span>
                {model.sizeBytes != null && (
                  <span className="text-xs text-slate-500">{formatBytes(model.sizeBytes)}</span>
                )}
              </li>
            ))}
          </ul>
          <p className="text-xs text-slate-500">
            {t.ollamaTotal(
              formatBytes(total),
              <code className="font-mono">{"ollama rm <model>"}</code>,
            )}
          </p>
        </>
      )}
    </section>
  );
}

function formatDate(iso: string): string {
  return new Date(iso).toLocaleDateString(locale(), { dateStyle: "medium" });
}
