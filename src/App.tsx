import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useState } from "react";
import { AddLanguageDialog } from "./components/AddLanguageDialog";
import { ChatView } from "./components/ChatView";
import { CorrectionsPanel } from "./components/CorrectionsPanel";
import { LlmBanner, useLlmStatus } from "./components/LlmBanner";
import { ModelsPage } from "./components/ModelsPage";
import { ProgressPage } from "./components/ProgressPage";
import { SettingsDialog, type SettingsTab } from "./components/SettingsDialog";
import { SetupWizard } from "./components/SetupWizard";
import { Sidebar } from "./components/Sidebar";
import { Toaster } from "./components/Toaster";
import { Tutorial } from "./components/Tutorial";
import type { Page, SidebarLanguage } from "./components/Sidebar";
import {
  api,
  errorMessage,
  type CefrLevel,
  type LearnerLanguage,
  type Message,
  type Profile,
  type Session,
  type SessionListItem,
  type Settings,
  type SupportedLanguage,
} from "./lib/ipc";
import {
  resolveUiLanguage,
  setUiLanguage,
  useMessages,
  useUiLanguage,
  type UiLanguage,
} from "./i18n";
import { languageView } from "./lib/languages";
import { toast } from "./lib/toast";

/** First run. Installs from before M5.4 already have a model: no wizard. */
const needsSetup = (s: Settings) => !s.setup.completed && !s.llm.model;

function App() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [profile, setProfile] = useState<Profile | null>(null);
  /** Packs Yappa supports, and the ones the learner studies (with levels). */
  const [supported, setSupported] = useState<SupportedLanguage[]>([]);
  const [learnerLangs, setLearnerLangs] = useState<LearnerLanguage[]>([]);
  const [addingLanguage, setAddingLanguage] = useState(false);
  const [sessions, setSessions] = useState<SessionListItem[]>([]);
  const [active, setActive] = useState<Session | null>(null);
  const [activeModel, setActiveModel] = useState<string>("");
  /** Settings is open, and the tab it opened on. */
  const [settingsTab, setSettingsTab] = useState<SettingsTab | null>(null);
  /** The open tutorial: shown by itself, or reopened from Settings. */
  const [tutorial, setTutorial] = useState<"first" | "replay" | null>(null);
  const [busy, setBusy] = useState(false);
  /** A page shown in the main area instead of a conversation. */
  const [page, setPage] = useState<Page | null>(null);
  const llm = useLlmStatus();
  /** The computer's language; the interface follows it on "system". */
  const [systemLanguage, setSystemLanguage] = useState<UiLanguage>("en");
  /** Nothing is drawn until the language is known, so English doesn't flash. */
  const [loaded, setLoaded] = useState(false);
  const uiLanguage = useUiLanguage();

  const refreshSessions = useCallback(() => {
    api
      .listSessions()
      .then(setSessions)
      .catch((e: unknown) => toast.error(errorMessage(e)));
  }, []);

  useEffect(() => {
    const system = api.getSystemLanguage().catch((): UiLanguage => "en");
    Promise.all([
      api.getSettings(),
      api.getProfile(),
      api.listSessions(),
      api.listLanguages(),
      system,
    ])
      .then(([s, p, list, langs, sys]) => {
        setUiLanguage(resolveUiLanguage(s.ui.language, sys));
        setSystemLanguage(sys);
        setSettings(s);
        setProfile(p);
        setSessions(list);
        setSupported(langs);
        // Closed halfway through last time. Learners with conversations from
        // before the tutorial existed don't need it. Decided once, here:
        // deleting the last conversation mustn't open it.
        if (!needsSetup(s) && !s.setup.tutorialSeen && list.length === 0) setTutorial("first");
      })
      .catch((e: unknown) => toast.error(errorMessage(e)))
      .finally(() => setLoaded(true));
  }, []);

  // The interface language changed in setup or Settings.
  const languagePref = settings?.ui.language;
  useEffect(() => {
    if (languagePref) setUiLanguage(resolveUiLanguage(languagePref, systemLanguage));
  }, [languagePref, systemLanguage]);

  // Levels live per language; reload when the active one or its level changes
  // (Settings → Languages changes levels, then reloads both).
  const activeLang = profile?.targetLang ?? null;
  const activeLevel = profile?.cefrLevel ?? null;
  useEffect(() => {
    if (!activeLang) return;
    api
      .listLearnerLanguages()
      .then(setLearnerLangs)
      .catch((e: unknown) => toast.error(errorMessage(e)));
  }, [activeLang, activeLevel]);

  const languages: SidebarLanguage[] = useMemo(
    () =>
      learnerLangs.map((l) => ({ ...l, view: languageView(supported, l.targetLang, uiLanguage) })),
    [learnerLangs, supported, uiLanguage],
  );
  const activeView = activeLang ? languageView(supported, activeLang) : null;

  /** Make `lang` the active language (sidebar section, Progress, Models). */
  async function activate(lang: string): Promise<Profile | null> {
    if (!profile) return null;
    if (profile.targetLang === lang) return profile;
    const p = await api.setActiveLanguage(lang);
    setProfile(p);
    return p;
  }

  function activateOrToast(lang: string) {
    activate(lang).catch((e: unknown) => toast.error(errorMessage(e)));
  }

  /** Levels changed in Settings: the sidebar badges and the active level. */
  async function refreshLanguages() {
    try {
      const [langs, p] = await Promise.all([api.listLearnerLanguages(), api.getProfile()]);
      setLearnerLangs(langs);
      setProfile(p);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }

  async function addLanguage(code: string, level: CefrLevel) {
    try {
      await api.addLearnerLanguage(code, level);
      setLearnerLangs(await api.listLearnerLanguages());
      await activate(code);
      setAddingLanguage(false);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }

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
    const unlisten = listen("menu://open-settings", () => setSettingsTab("general"));
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  /** Start a conversation in `lang` (default: the active language). */
  async function newConversation(lang = activeLang) {
    if (!lang) return;
    setPage(null);
    try {
      await activate(lang);
      // Reuse the current conversation if nothing has been said yet in it.
      const current = sessions.find((s) => s.id === active?.id);
      if (active && current && current.messageCount === 0 && current.targetLang === lang) return;
      if (active && !active.endedAt) await api.endSession(active.id);
      const session = await api.startSession(lang);
      setActive(session);
      setActiveModel(session.llmModel);
      refreshSessions();
    } catch (e) {
      toast.error(errorMessage(e));
      void llm.recheck();
      if (!settings?.llm.model) setSettingsTab("models");
    }
  }

  /** Settings → General → "Show tutorial". */
  function replayTutorial() {
    void api.stopPlayback().catch(() => {});
    setSettingsTab(null);
    setTutorial("replay");
  }

  /** Close the tutorial for good, then run `next`. */
  async function closeTutorial(next?: () => void) {
    setTutorial(null);
    if (settings && !settings.setup.tutorialSeen) {
      try {
        // Saved before `next`, which may save settings of its own.
        const setup = { ...settings.setup, tutorialSeen: true };
        setSettings(await api.updateSettings({ ...settings, setup }));
      } catch (e) {
        toast.error(errorMessage(e));
      }
    }
    next?.();
  }

  function selectSession(id: string) {
    const item = sessions.find((s) => s.id === id);
    if (!item) return;
    setPage(null);
    activateOrToast(item.targetLang);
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
      archivedAt: item.archivedAt,
    });
    setActiveModel(item.llmModel);
  }

  async function archiveSession(id: string, archived: boolean) {
    try {
      await api.archiveSession(id, archived);
      // An archived chat leaves the list, so don't keep it open.
      if (archived && active?.id === id) setActive(null);
      refreshSessions();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }

  async function deleteSession(id: string) {
    try {
      // Close it first: leaving the chat stops its mic and voice.
      if (active?.id === id) setActive(null);
      await api.deleteSession(id);
      refreshSessions();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }

  if (!loaded) return <Toaster />;

  return (
    <div className="flex h-full bg-slate-50 text-slate-900">
      <Sidebar
        languages={languages}
        activeLang={activeLang}
        sessions={sessions}
        activeId={active?.id ?? null}
        onSelect={selectSession}
        onArchive={(id, archived) => void archiveSession(id, archived)}
        onDelete={(id) => void deleteSession(id)}
        onNew={(lang) => void newConversation(lang)}
        onActivate={activateOrToast}
        onAddLanguage={() => setAddingLanguage(true)}
        onOpenSettings={() => setSettingsTab("general")}
        onOpenPage={setPage}
        page={page}
        busy={busy}
      />

      <main className="flex min-h-0 min-w-0 flex-1 flex-col">
        <LlmBanner status={llm.status} checking={llm.checking} onRetry={() => void llm.recheck()} />
        {page === "progress" ? (
          activeLang && (
            <ProgressPage
              // A fresh page (and "Loading…") per language.
              key={activeLang}
              targetLang={activeLang}
              languages={languages}
              onSelectLanguage={activateOrToast}
            />
          )
        ) : page === "models" && settings ? (
          <ModelsPage settings={settings} language={activeView} />
        ) : active && !active.endedAt ? (
          <ChatView
            key={active.id}
            sessionId={active.id}
            model={activeModel}
            languageName={languageView(supported, active.targetLang).inSentence}
            targetLang={active.targetLang}
            nativeLang={profile?.nativeLang ?? "und"}
            onOpenSettings={() => setSettingsTab("general")}
            onTurnDone={refreshSessions}
            onTurnFailed={() => void llm.recheck()}
            onBusyChange={setBusy}
            // Paused (mic closed) while the tutorial is open over the chat.
            handsFree={(settings?.vad.handsFree ?? false) && !tutorial}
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
            languageName={activeView?.inSentence ?? null}
            hasModel={!!settings?.llm.model}
            onNew={() => void newConversation()}
            onOpenSettings={() => setSettingsTab("models")}
          />
        )}
      </main>

      {settings && profile && needsSetup(settings) ? (
        <SetupWizard
          settings={settings}
          profile={profile}
          supported={supported}
          onSettingsChange={setSettings}
          onDone={(s, p) => {
            setSettings(s);
            if (!s.setup.tutorialSeen) setTutorial("first");
            if (!p) return;
            setProfile(p);
            api
              .listLearnerLanguages()
              .then(setLearnerLangs)
              .catch((e: unknown) => toast.error(errorMessage(e)));
          }}
        />
      ) : null}

      {addingLanguage && (
        <AddLanguageDialog
          supported={supported}
          added={learnerLangs.map((l) => l.targetLang)}
          onAdd={addLanguage}
          onCancel={() => setAddingLanguage(false)}
        />
      )}

      {tutorial && settings && (
        <Tutorial
          hasModel={!!settings.llm.model}
          replay={tutorial === "replay"}
          onClose={() => void closeTutorial()}
          onStart={() =>
            void closeTutorial(() =>
              settings.llm.model ? void newConversation() : setSettingsTab("models"),
            )
          }
        />
      )}

      {/* ⌘, during the tutorial: Settings opens once it closes. */}
      {settingsTab && !tutorial && settings && profile && (
        <SettingsDialog
          initialTab={settingsTab}
          settings={settings}
          profile={profile}
          languages={languages}
          onSettingsChange={setSettings}
          onLlmAddressChange={() => void llm.recheck()}
          onProfileChange={setProfile}
          onLevelChange={() => void refreshLanguages()}
          onShowTutorial={replayTutorial}
          busy={busy}
          onClose={() => setSettingsTab(null)}
        />
      )}

      <Toaster />
    </div>
  );
}

function Welcome({
  languageName,
  hasModel,
  onNew,
  onOpenSettings,
}: {
  languageName: string | null;
  hasModel: boolean;
  onNew: () => void;
  onOpenSettings: () => void;
}) {
  const t = useMessages().app;
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-4 p-8 text-center">
      <h1 className="text-3xl font-semibold">{t.welcomeTitle}</h1>
      <p className="max-w-md text-slate-600">{t.welcomeBody(languageName)}</p>
      {hasModel ? (
        <button
          type="button"
          onClick={onNew}
          className="rounded-md bg-indigo-600 px-4 py-2 font-medium text-white hover:bg-indigo-500"
        >
          {t.startConversation}
        </button>
      ) : (
        <button
          type="button"
          onClick={onOpenSettings}
          className="rounded-md bg-indigo-600 px-4 py-2 font-medium text-white hover:bg-indigo-500"
        >
          {t.chooseTutorModel}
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
  const t = useMessages().app;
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
    <div className="flex min-h-0 flex-1">
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div className="min-h-0 flex-1 overflow-y-auto px-6 py-6">
          <div className="mx-auto flex max-w-2xl flex-col gap-3">
            {messages?.length === 0 && (
              <p className="py-12 text-center text-slate-500">{t.nothingSaid}</p>
            )}
            {messages?.some((m) => m.role === "user") && (
              <section className="mb-3 rounded-lg border border-indigo-100 bg-indigo-50/60 px-4 py-3">
                <h2 className="mb-1 text-xs font-medium tracking-wide text-indigo-800 uppercase">
                  {t.summary}
                </h2>
                {summary ? (
                  <p className="text-sm leading-relaxed text-slate-800">{summary}</p>
                ) : (
                  <p className="text-sm text-slate-500">{t.summaryPending}</p>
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
          {t.ended(
            <button type="button" onClick={onContinue} className="text-indigo-600 hover:underline">
              {t.continueIt}
            </button>,
            <button type="button" onClick={onNew} className="text-indigo-600 hover:underline">
              {t.startNewOne}
            </button>,
          )}
        </div>
      </div>
      <CorrectionsPanel sessionId={sessionId} messages={messages ?? []} />
    </div>
  );
}

export default App;
