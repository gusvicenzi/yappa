import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import {
  api,
  errorMessage,
  type DownloadProgress,
  type LanguageSpeechModel,
  type ModelStatus,
  type Settings,
  type SupportedLanguage,
} from "../lib/ipc";
import { useMessages } from "../i18n";
import { languageView, supportsLanguage } from "../lib/languages";
import { formatBytes } from "../lib/format";
import { LicenseDialog } from "./LicenseDialog";

interface Props {
  settings: Settings;
  onSave: (stt: Settings["stt"]) => void;
  /** Show only this language (Settings → Languages). */
  only: string;
}

/**
 * Settings → Languages: which Whisper model understands one of the learner's
 * languages (Rust `stt::resolve_model`), with an override and a download
 * button when the model isn't there yet.
 */
export function LanguageSpeechModels({ settings, onSave, only }: Props) {
  const t = useMessages().speechModels;
  const [rows, setRows] = useState<LanguageSpeechModel[]>([]);
  const [supported, setSupported] = useState<SupportedLanguage[]>([]);
  const [catalog, setCatalog] = useState<ModelStatus[]>([]);
  const [licenseFor, setLicenseFor] = useState<ModelStatus | null>(null);
  const [progress, setProgress] = useState<DownloadProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(
    () =>
      Promise.all([api.listSpeechModelsByLang(), api.listLanguages(), api.listModels()])
        .then(([byLang, langs, models]) => {
          setRows(byLang.filter((r) => r.targetLang === only));
          setSupported(langs);
          setCatalog(models.filter((m) => m.kind === "stt"));
        })
        .catch((e: unknown) => setError(errorMessage(e))),
    [only],
  );

  // Re-resolve whenever the speech settings change (here or in the
  // default-model picker below, which also downloads).
  useEffect(() => {
    void refresh();
  }, [refresh, settings.stt]);

  useEffect(() => {
    const unlisten = listen<DownloadProgress>("models://progress", (e) => setProgress(e.payload));
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  function pick(lang: string, modelId: string) {
    const modelByLang = { ...settings.stt.modelByLang };
    if (modelId) modelByLang[lang] = modelId;
    else delete modelByLang[lang];
    onSave({ ...settings.stt, modelByLang });
  }

  async function download(model: ModelStatus) {
    setLicenseFor(null);
    setError(null);
    setProgress({ id: model.id, downloaded: 0, total: model.sizeBytes });
    try {
      await api.downloadModel(model.id, true);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setProgress(null);
      await refresh();
    }
  }

  if (rows.length === 0) return null;

  return (
    <div className="space-y-2">
      <div>
        {rows.map((row) => {
          const lang = languageView(supported, row.targetLang);
          const options = catalog.filter((m) => supportsLanguage(m, row.targetLang));
          const model = catalog.find((m) => m.id === row.modelId);
          const downloading = progress?.id === row.modelId;
          return (
            <div key={row.targetLang} className="space-y-1 text-sm">
              <div className="flex items-center gap-2">
                <select
                  id={`stt-${row.targetLang}`}
                  aria-label={t.modelFor(lang.inSentence)}
                  value={settings.stt.modelByLang[row.targetLang] ?? ""}
                  onChange={(e) => pick(row.targetLang, e.target.value)}
                  className="min-w-0 flex-1 rounded-md border border-slate-300 px-2 py-1 text-sm"
                >
                  <option value="">{t.automatic}</option>
                  {options.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.name}
                      {m.installed ? "" : t.notDownloaded}
                    </option>
                  ))}
                </select>
              </div>
              <p className="flex items-center gap-2 text-xs text-slate-500">
                <span className="flex-1">
                  {t.uses(row.name)} {t.sources[row.source]}
                </span>
                {!row.installed && model && (
                  <button
                    type="button"
                    disabled={!!progress}
                    onClick={() => setLicenseFor(model)}
                    className="shrink-0 rounded border border-indigo-600 px-2 py-0.5 text-indigo-700 hover:bg-indigo-50 disabled:opacity-50"
                  >
                    {downloading && progress
                      ? `${Math.round((100 * progress.downloaded) / (progress.total || 1))}%`
                      : t.download(formatBytes(model.sizeBytes))}
                  </button>
                )}
              </p>
              {!row.installed && (
                <p className="text-xs text-amber-700">{t.downloadToTalk(lang.inSentence)}</p>
              )}
            </div>
          );
        })}
      </div>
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
