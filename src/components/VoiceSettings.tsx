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
import { languageView } from "../lib/languages";
import { Flag } from "./flags/Flag";

interface Props {
  settings: Settings;
  onSave: (tts: Settings["tts"]) => Promise<void>;
}

/**
 * Tutor voice: auto-speak, then one row per learner language with its voice
 * engine (when there's a choice), voice and a preview. The speed slider shows
 * when some language's engine supports speed. Routing: Rust `tts::router`.
 */
export function VoiceSettings({ settings, onSave }: Props) {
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
        setLangs(mine);
        setSupported(all);
      })
      .catch((e: unknown) => setLoadError(errorMessage(e)));
  }, []);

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
      <label className="flex items-center gap-2 text-sm">
        <input
          type="checkbox"
          checked={tts.autoSpeak}
          onChange={(e) => void onSave({ ...tts, autoSpeak: e.target.checked })}
          className="h-4 w-4 rounded border-slate-300"
        />
        Speak the tutor&apos;s replies out loud
      </label>

      {loadError ? (
        <p className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800">
          {loadError}
        </p>
      ) : (
        <ul className="divide-y divide-slate-100 rounded-md border border-slate-200">
          {langs.map((l) => {
            const code = l.targetLang;
            const lang = languageView(supported, code);
            const info = infos[code];
            return (
              <li key={code} className="space-y-1 px-3 py-2 text-sm">
                <div className="flex items-center gap-2">
                  <Flag flag={lang.flag} code={lang.code} />
                  <label htmlFor={`voice-${code}`} className="w-24 shrink-0 font-medium">
                    {lang.name}
                  </label>
                  {info && info.engines.length > 1 && (
                    <select
                      aria-label={`Voice engine for ${lang.name}`}
                      value={info.engine}
                      onChange={(e) => pickEngine(code, e.target.value)}
                      className="min-w-0 flex-1 rounded-md border border-slate-300 px-2 py-1 text-sm"
                    >
                      {info.engines.map((e) => (
                        <option key={e.id} value={e.id}>
                          {e.name}
                        </option>
                      ))}
                    </select>
                  )}
                  {info && !info.error && (
                    <>
                      <select
                        id={`voice-${code}`}
                        value={tts.voiceByLang[code] ?? ""}
                        onChange={(e) => pickVoice(code, e.target.value)}
                        className="min-w-0 flex-1 rounded-md border border-slate-300 px-2 py-1 text-sm"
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
                        onClick={() => togglePreview(code)}
                        aria-label={
                          previewing === code
                            ? `Stop the ${lang.name} voice preview`
                            : `Play the ${lang.name} voice preview`
                        }
                        title={previewing === code ? "Stop" : "Hear this voice"}
                        className="w-8 shrink-0 rounded-md border border-slate-300 py-1 text-sm hover:bg-slate-50"
                      >
                        {previewing === code ? "■" : "▶"}
                      </button>
                    </>
                  )}
                </div>
                {!info ? (
                  <p className="text-xs text-slate-500">Loading voices…</p>
                ) : (
                  info.error && <p className="text-xs text-amber-700">{info.error}</p>
                )}
              </li>
            );
          })}
        </ul>
      )}

      {anySpeed && (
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
          <p className="text-xs text-slate-500">Only for voices that support speed changes.</p>
        </div>
      )}
      {previewError && (
        <p className="text-sm text-amber-800">Couldn&apos;t play the preview: {previewError}</p>
      )}
    </div>
  );
}
