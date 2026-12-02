import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { ChatView } from "./components/ChatView";
import { CorrectionsPanel } from "./components/CorrectionsPanel";
import { LlmBanner, useLlmStatus } from "./components/LlmBanner";
import { ModelsPage } from "./components/ModelsPage";
import { ProgressPage } from "./components/ProgressPage";
import { SettingsDialog } from "./components/SettingsDialog";
import { SetupWizard } from "./components/SetupWizard";
import { Sidebar } from "./components/Sidebar";
import { Toaster } from "./components/Toaster";
import type { Page } from "./components/Sidebar";
import {
  api,
  errorMessage,
  type Message,
  type Profile,
  type Session,
  type SessionListItem,
  type Settings,
} from "./lib/ipc";
import { toast } from "./lib/toast";

function App() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [profile, setProfile] = useState<Profile | null>(null);
  const [sessions, setSessions] = useState<SessionListItem[]>([]);
  const [active, setActive] = useState<Session | null>(null);
  const [activeModel, setActiveModel] = useState<string>("");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  /** A page shown in the main area instead of a conversation. */
  const [page, setPage] = useState<Page | null>(null);
  const llm = useLlmStatus();

  const refreshSessions = useCallback(() => {
    api
      .listSessions()
      .then(setSessions)
      .catch((e: unknown) => toast.error(errorMessage(e)));
  }, []);

  useEffect(() => {
    Promise.all([api.getSettings(), api.getProfile(), api.listSessions()])
      .then(([s, p, list]) => {
        setSettings(s);
        setProfile(p);
        setSessions(list);
      })
      .catch((e: unknown) => toast.error(errorMessage(e)));
  }, []);

  async function saveHandsFree(handsFree: boolean) {
    if (!settings) return;
    try {
      setSettings(await api.updateSettings({ ...settings, vad: { ...settings.vad, handsFree } }));
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }

  // A summary is written in the background after a session ends.
  useEffect(() => {
    const unlisten = listen("session://summary", () => refreshSessions());
    return () => {
      void unlisten.then((off) => off());
    };
  }, [refreshSessions]);

  // "Yappa → Settings…" (⌘,) in the macOS menu bar.
  useEffect(() => {
    const unlisten = listen("menu://open-settings", () => setSettingsOpen(true));
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  async function newConversation() {
    setPage(null);
    try {
      // Reuse the current conversation if nothing has been said yet.
      const current = sessions.find((s) => s.id === active?.id);
      if (active && current && current.messageCount === 0) return;
      if (active && !active.endedAt) await api.endSession(active.id);
      const session = await api.startSession(profile?.targetLang ?? "en");
      setActive(session);
      setActiveModel(session.llmModel);
      refreshSessions();
    } catch (e) {
      toast.error(errorMessage(e));
      void llm.recheck();
      if (!settings?.llm.model) setSettingsOpen(true);
    }
  }

  function selectSession(id: string) {
    const item = sessions.find((s) => s.id === id);
    if (!item) return;
    setPage(null);
    setActive({
      id: item.id,
      profileId: profile?.id ?? "",
      targetLang: item.targetLang,
      scenario: null,
      llmProvider: settings?.engines.llm ?? "",
      llmModel: item.llmModel,
      startedAt: item.startedAt,
      endedAt: item.endedAt,
      summary: null,
    });
    setActiveModel(item.llmModel);
  }

  return (
    <div className="flex h-full bg-slate-50 text-slate-900">
      <Sidebar
        sessions={sessions}
        activeId={active?.id ?? null}
        onSelect={selectSession}
        onNew={() => void newConversation()}
        onOpenSettings={() => setSettingsOpen(true)}
        onOpenPage={setPage}
        page={page}
        busy={busy}
      />

      <main className="flex min-w-0 flex-1 flex-col">
        <LlmBanner status={llm.status} checking={llm.checking} onRetry={() => void llm.recheck()} />
        {page === "progress" ? (
          <ProgressPage targetLang={profile?.targetLang ?? "en"} />
        ) : page === "models" && settings ? (
          <ModelsPage settings={settings} />
        ) : active && !active.endedAt ? (
          <ChatView
            key={active.id}
            sessionId={active.id}
            model={activeModel}
            onTurnDone={refreshSessions}
            onTurnFailed={() => void llm.recheck()}
            onBusyChange={setBusy}
            handsFree={settings?.vad.handsFree ?? false}
            onHandsFreeChange={(on) => void saveHandsFree(on)}
          />
        ) : active ? (
          <EndedSession
            sessionId={active.id}
            summary={sessions.find((s) => s.id === active.id)?.summary ?? null}
            onNew={() => void newConversation()}
            // Show the chat again; the backend reopens the session when the
            // next message is sent (and rewrites its summary when it ends).
            onContinue={() => setActive({ ...active, endedAt: null })}
          />
        ) : (
          <Welcome
            hasModel={!!settings?.llm.model}
            onNew={() => void newConversation()}
            onOpenSettings={() => setSettingsOpen(true)}
          />
        )}
      </main>

      {/* First run. Installs from before M5.4 already have a model: no wizard. */}
      {settings && !settings.setup.completed && !settings.llm.model ? (
        <SetupWizard settings={settings} onDone={setSettings} />
      ) : null}

      {settingsOpen && settings && profile && (
        <SettingsDialog
          settings={settings}
          profile={profile}
          onSettingsChange={setSettings}
          onProfileChange={setProfile}
          onClose={() => setSettingsOpen(false)}
        />
      )}

      <Toaster />
    </div>
  );
}

function Welcome({
  hasModel,
  onNew,
  onOpenSettings,
}: {
  hasModel: boolean;
  onNew: () => void;
  onOpenSettings: () => void;
}) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-4 p-8 text-center">
      <h1 className="text-3xl font-semibold">Ready to practice?</h1>
      <p className="max-w-md text-slate-600">
        Chat with a friendly tutor in English. Everything runs on your computer.
      </p>
      {hasModel ? (
        <button
          type="button"
          onClick={onNew}
          className="rounded-md bg-indigo-600 px-4 py-2 font-medium text-white hover:bg-indigo-500"
        >
          Start a conversation
        </button>
      ) : (
        <button
          type="button"
          onClick={onOpenSettings}
          className="rounded-md bg-indigo-600 px-4 py-2 font-medium text-white hover:bg-indigo-500"
        >
          Choose a tutor model
        </button>
      )}
    </div>
  );
}

/** Read-only transcript of a finished conversation. */
function EndedSession({
  sessionId,
  summary,
  onNew,
  onContinue,
}: {
  sessionId: string;
  summary: string | null;
  onNew: () => void;
  onContinue: () => void;
}) {
  const [messages, setMessages] = useState<Message[] | null>(null);
  useEffect(() => {
    api
      .getSessionMessages(sessionId)
      .then(setMessages)
      .catch((e: unknown) => {
        toast.error(errorMessage(e));
        setMessages([]);
      });
  }, [sessionId]);

  return (
    <div className="flex h-full">
      <div className="flex h-full min-w-0 flex-1 flex-col">
        <div className="flex-1 overflow-y-auto px-6 py-6">
          <div className="mx-auto flex max-w-2xl flex-col gap-3">
            {messages?.length === 0 && (
              <p className="py-12 text-center text-slate-500">
                Nothing was said in this conversation.
              </p>
            )}
            {messages?.some((m) => m.role === "user") && (
              <section className="mb-3 rounded-lg border border-indigo-100 bg-indigo-50/60 px-4 py-3">
                <h2 className="mb-1 text-xs font-medium tracking-wide text-indigo-800 uppercase">
                  Summary
                </h2>
                {summary ? (
                  <p className="text-sm leading-relaxed text-slate-800">{summary}</p>
                ) : (
                  <p className="text-sm text-slate-500">
                    The tutor writes a summary a few seconds after a conversation ends.
                  </p>
                )}
              </section>
            )}
            {messages?.map((m) => (
              <div key={m.id} className={`flex ${m.role === "user" ? "justify-end" : ""}`}>
                <div
                  className={`max-w-[80%] rounded-2xl px-4 py-2 text-[15px] whitespace-pre-wrap ${
                    m.role === "user"
                      ? "bg-indigo-600/80 text-white"
                      : "border border-slate-200 bg-white"
                  }`}
                >
                  {m.text}
                </div>
              </div>
            ))}
          </div>
        </div>
        <div className="border-t border-slate-200 bg-white px-6 py-4 text-center text-sm text-slate-600">
          This conversation has ended.{" "}
          <button type="button" onClick={onContinue} className="text-indigo-600 hover:underline">
            Continue it
          </button>{" "}
          or{" "}
          <button type="button" onClick={onNew} className="text-indigo-600 hover:underline">
            start a new one
          </button>
        </div>
      </div>
      <CorrectionsPanel sessionId={sessionId} messages={messages ?? []} />
    </div>
  );
}

export default App;
