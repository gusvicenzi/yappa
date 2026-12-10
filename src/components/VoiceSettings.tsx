import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import {
  api,
  errorMessage,
  type LearnerLanguage,
  type Settings,
  type SupportedLanguage,
  type TtsInfo,
} from "../lib/ipc";
import { locale as lang, useMessages } from "../i18n";
import { languageView } from "../lib/languages";

interface Props {
  settings: Settings;
  onSave: (tts: Settings["tts"]) => Promise<void>;
  /** Show only this language's voice (Settings → Languages). */
  only: string;
}

/**
 * Tutor voice for one learner language: its voice engine (when there's a
 * choice), voice and a preview. The speed slider shows when that engine
 * supports speed. Routing: Rust `tts::router`.
 */
export function VoiceSettings({ settings, onSave, only }: Props) {
  const t = useMessages().voices;
  const tts = settings.tts;
  const [langs, setLangs] = useState<LearnerLanguage[]>([]);
  const [supported, setSupported] = useState<SupportedLanguage[]>([]);
  const [infos, setInfos] = useState<Record<string, TtsInfo>>({});
  const [loadError, setLoadError] = useState<string | null>(null);
  /** The language whose preview was started here and hasn't finished yet. */
  const [previewing, setPreviewingState] = useState<string | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  /** Audio for the current preview has started playing. Starting a preview
   * first stops any reply that is playing, which emits `playing: false`;
   * only a `false` after a `true` means the preview finished. */
  const heardRef = useRef(false);
  /** Mirrors `previewing` for the event listeners below. */
  const previewingRef = useRef<string | null>(null);

  useEffect(() => {
    Promise.all([api.listLearnerLanguages(), api.listLanguages()])
      .then(([mine, all]) => {
        setLangs(mine.filter((l) => l.targetLang === only));
        setSupported(all);
      })
      .catch((e: unknown) => setLoadError(errorMessage(e)));
  }, [only]);

  // Voices depend on each language's engine, so reload when that changes.
  const engineKey = JSON.stringify(tts.engineByLang);
  useEffect(() => {
    let cancelled = false;
    Promise.all(langs.map((l) => api.getTtsInfo(l.targetLang)))
      .then((list) => {
        if (cancelled) return;
        setInfos(Object.fromEntries(langs.map((l, i) => [l.targetLang, list[i]])));
      })
      .catch((e: unknown) => !cancelled && setLoadError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [langs, engineKey]);

  useEffect(() => {
    const offState = listen<{ playing: boolean }>("tts://state", (e) => {
      if (!previewingRef.current) return;
      if (e.payload.playing) {
        heardRef.current = true;
      } else if (heardRef.current) {
        heardRef.current = false;
        setPreviewing(null);
      }
    });
    const offError = listen<{ message: string }>("tts://error", (e) => {
      if (!previewingRef.current) return;
      heardRef.current = false;
      setPreviewing(null);
      setPreviewError(e.payload.message);
    });
    return () => {
      void offState.then((off) => off());
      void offError.then((off) => off());
    };
  }, []);

  // Closing Settings (or switching to another language's tab) unmounts this:
  // stop a preview that is still playing, so it doesn't outlive the dialog.
  useEffect(
    () => () => {
      if (previewingRef.current) void api.stopPlayback();
    },
    [],
  );

  function setPreviewing(lang: string | null) {
    previewingRef.current = lang;
    setPreviewingState(lang);
  }

  function stopPreview() {
    heardRef.current = false;
    setPreviewing(null);
    void api.stopPlayback();
  }

  function togglePreview(lang: string) {
    setPreviewError(null);
    if (previewing === lang) {
      stopPreview();
      return;
    }
    heardRef.current = false;
    setPreviewing(lang);
    api.previewVoice(lang, tts.voiceByLang[lang] ?? null).catch((e: unknown) => {
      setPreviewing(null);
      setPreviewError(errorMessage(e));
    });
  }

  function pickVoice(lang: string, voice: string) {
    if (previewing) stopPreview();
    const voiceByLang = { ...tts.voiceByLang };
    if (voice) voiceByLang[lang] = voice;
    else delete voiceByLang[lang];
    void onSave({ ...tts, voiceByLang });
  }

  function pickEngine(lang: string, engine: string) {
    if (previewing) stopPreview();
    // A voice belongs to one engine, so a new engine starts on its default.
    const engineByLang = { ...tts.engineByLang, [lang]: engine };
    const voiceByLang = { ...tts.voiceByLang };
    delete voiceByLang[lang];
    void onSave({ ...tts, engineByLang, voiceByLang });
  }

  const anySpeed = Object.values(infos).some((i) => i.speed && !i.error);

  return (
    <div className="space-y-3">
      {loadError ? (
        <p className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800">
          {loadError}
        </p>
      ) : (
        <div>
          {langs.map((l) => {
            const code = l.targetLang;
            const lang = languageView(supported, code);
            const info = infos[code];
            return (
              <div key={code} className="space-y-1 text-sm">
                <div className="flex items-center gap-2">
                  {info && info.engines.length > 1 && (
                    <select
                      aria-label={t.engineFor(lang.inSentence)}
                      value={info.engine}
                      onChange={(e) => pickEngine(code, e.target.value)}
                      className="min-w-0 flex-1 rounded-md border border-slate-300 px-2 py-1 text-sm"
                    >
                      {info.engines.map((e) => (
                        <option key={e.id} value={e.id}>
                          {e.name}
                          {e.accentNote ? ` · ${e.accentNote}` : ""}
                        </option>
                      ))}
                    </select>
                  )}
                  {info && !info.error && (
                    <>
                      <select
                        id={`voice-${code}`}
                        aria-label={t.voiceFor(lang.inSentence)}
                        value={tts.voiceByLang[code] ?? ""}
                        onChange={(e) => pickVoice(code, e.target.value)}
                        className="min-w-0 flex-1 rounded-md border border-slate-300 px-2 py-1 text-sm"
                      >
                        <option value="">{t.default}</option>
                        {info.voices.map((v) => (
                          <option key={v.id} value={v.id}>
                            {v.name}
                          </option>
                        ))}
                      </select>
                      <button
                        type="button"
                        onClick={() => togglePreview(code)}
                        aria-label={
                          previewing === code
                            ? t.stopPreview(lang.inSentence)
                            : t.playPreview(lang.inSentence)
                        }
                        title={previewing === code ? t.stop : t.hear}
                        className="w-8 shrink-0 rounded-md border border-slate-300 py-1 text-sm hover:bg-slate-50"
                      >
                        {previewing === code ? "■" : "▶"}
                      </button>
                    </>
                  )}
                </div>
                {!info ? (
                  <p className="text-xs text-slate-500">{t.loading}</p>
                ) : (
                  info.error && <p className="text-xs text-amber-700">{errorMessage(info.error)}</p>
                )}
              </div>
            );
          })}
        </div>
      )}

      {anySpeed && (
        <div className="space-y-1">
          <label htmlFor="speed" className="text-sm font-medium">
            {t.speed(tts.speed.toLocaleString(lang(), { minimumFractionDigits: 1 }))}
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
          <p className="text-xs text-slate-500">{t.speedHint}</p>
        </div>
      )}
      {previewError && <p className="text-sm text-amber-800">{t.previewFailed(previewError)}</p>}
    </div>
  );
}
