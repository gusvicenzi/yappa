import { useEffect, useState } from "react";
import { api, errorMessage, type AppInfo } from "./lib/ipc";

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .getAppInfo()
      .then(setInfo)
      .catch((e: unknown) => setError(errorMessage(e)));
  }, []);

  return (
    <main className="flex h-full items-center justify-center bg-slate-50 p-8 text-slate-900">
      <div className="w-full max-w-xl space-y-6">
        <header>
          <h1 className="text-4xl font-semibold">Hello 👋</h1>
          <p className="mt-2 text-slate-600">
            Yappa is set up. Conversations with your tutor are coming in the next milestone.
          </p>
        </header>

        {error && (
          <p className="rounded-md border border-red-200 bg-red-50 p-3 text-sm text-red-700">
            {error}
          </p>
        )}

        {info && (
          <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-2 rounded-lg border border-slate-200 bg-white p-4 text-sm">
            <Row label="Version" value={info.version} />
            <Row label="Database" value={info.dbPath} mono />
            <Row
              label="Learner"
              value={`${info.profile.displayName} · ${info.profile.targetLang} · ${info.profile.cefrLevel}`}
            />
            <Row
              label="Engines"
              value={`LLM ${info.engines.llm} · STT ${info.engines.stt} · TTS ${info.engines.tts}`}
            />
          </dl>
        )}
      </div>
    </main>
  );
}

function Row({ label, value, mono }: { label: string; value: string; mono?: boolean }) {
  return (
    <>
      <dt className="text-slate-500">{label}</dt>
      <dd className={mono ? "font-mono text-xs break-all" : ""}>{value}</dd>
    </>
  );
}

export default App;
