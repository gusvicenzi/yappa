import { useEffect, useState } from "react";
import type { LearnerLanguage, SessionListItem } from "../lib/ipc";
import type { LanguageView } from "../lib/languages";
import { Flag } from "./flags/Flag";

/** Pages the sidebar can open in the main area. */
export type Page = "progress" | "models";

/** A learner language as the sidebar shows it. */
export type SidebarLanguage = LearnerLanguage & { view: LanguageView };

interface Props {
  languages: SidebarLanguage[];
  /** The active language's code (`profile.targetLang`). */
  activeLang: string | null;
  sessions: SessionListItem[];
  activeId: string | null;
  onSelect: (id: string) => void;
  /** Start a conversation in `lang` (the section's "+"). */
  onNew: (lang: string) => void;
  /** Make `lang` the active language (click on a section header). */
  onActivate: (lang: string) => void;
  onAddLanguage: () => void;
  onOpenSettings: () => void;
  onOpenPage: (page: Page) => void;
  /** The page showing, if any (no session is highlighted then). */
  page: Page | null;
  busy: boolean;
}

const OPEN_KEY = "yappa.sidebar.open";

/**
 * Which sections are open. A section the learner never toggled is open only
 * while it's the active one; a toggle is remembered across launches.
 */
function useOpenSections(activeLang: string | null) {
  const [open, setOpen] = useState<Record<string, boolean>>(() => {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem(OPEN_KEY) ?? "{}");
      return saved && typeof saved === "object" ? (saved as Record<string, boolean>) : {};
    } catch {
      return {};
    }
  });
  useEffect(() => {
    localStorage.setItem(OPEN_KEY, JSON.stringify(open));
  }, [open]);
  const isOpen = (lang: string) => open[lang] ?? lang === activeLang;
  const toggle = (lang: string) => setOpen((o) => ({ ...o, [lang]: !isOpen(lang) }));
  const reveal = (lang: string) => setOpen((o) => ({ ...o, [lang]: true }));
  return [isOpen, toggle, reveal] as const;
}

export function Sidebar({
  languages,
  activeLang,
  sessions,
  activeId,
  onSelect,
  onNew,
  onActivate,
  onAddLanguage,
  onOpenSettings,
  onOpenPage,
  page,
  busy,
}: Props) {
  const [isSectionOpen, toggle, reveal] = useOpenSections(activeLang);

  return (
    <aside className="flex w-64 shrink-0 flex-col border-r border-slate-200 bg-white">
      <div className="flex items-center justify-between px-4 pt-4 pb-3">
        <span className="text-lg font-semibold tracking-tight">Yappa</span>
        <button
          type="button"
          onClick={onOpenSettings}
          className="rounded-md px-2 py-1 text-sm text-slate-600 hover:bg-slate-100"
        >
          Settings
        </button>
      </div>

      <nav className="flex-1 space-y-1 overflow-y-auto px-2 pb-4">
        {languages.map((lang) => {
          const code = lang.targetLang;
          const isActive = code === activeLang;
          const isOpen = isSectionOpen(code);
          const items = sessions.filter((s) => s.targetLang === code);
          return (
            <section key={code} aria-label={lang.view.name}>
              <div
                className={`group flex items-center rounded-md ${
                  isActive ? "bg-indigo-50 text-indigo-900" : "hover:bg-slate-100"
                }`}
              >
                <button
                  type="button"
                  onClick={() => toggle(code)}
                  aria-expanded={isOpen}
                  aria-label={`${isOpen ? "Collapse" : "Expand"} ${lang.view.name}`}
                  className="w-6 shrink-0 py-2 text-sm text-slate-400 hover:text-slate-700"
                >
                  <span
                    className={`inline-block transition-transform ${isOpen ? "rotate-90" : ""}`}
                  >
                    ▸
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    // Clicking the active section's name opens or closes it.
                    if (isActive) {
                      toggle(code);
                    } else {
                      reveal(code);
                      onActivate(code);
                    }
                  }}
                  disabled={busy && !isActive}
                  title={lang.view.nativeName}
                  className="flex min-w-0 flex-1 items-center gap-2 py-2 text-left text-sm font-medium disabled:opacity-50"
                >
                  <Flag flag={lang.view.flag} code={code} />
                  <span className="truncate">{lang.view.name}</span>
                  <span className="ml-auto rounded bg-white/80 px-1.5 py-0.5 text-[10px] font-semibold text-slate-600 ring-1 ring-slate-200">
                    {lang.cefrLevel}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    reveal(code);
                    onNew(code);
                  }}
                  disabled={busy}
                  aria-label={`New conversation in ${lang.view.name}`}
                  title={`New conversation in ${lang.view.name}`}
                  className="mx-1 rounded px-1.5 text-lg leading-7 text-slate-500 hover:bg-white hover:text-indigo-700 disabled:opacity-50"
                >
                  +
                </button>
              </div>

              {isOpen && (
                <ul className="mt-0.5 mb-2 space-y-0.5 pl-3">
                  {items.length === 0 && (
                    <li className="px-2 py-1.5 text-xs text-slate-500">No conversations yet.</li>
                  )}
                  {items.map((s) => (
                    <li key={s.id}>
                      <button
                        type="button"
                        onClick={() => onSelect(s.id)}
                        className={`w-full rounded-md px-2 py-1.5 text-left text-sm ${
                          s.id === activeId && !page
                            ? "bg-indigo-100/70 text-indigo-900"
                            : "hover:bg-slate-100"
                        }`}
                      >
                        <span className="line-clamp-1 font-medium">
                          {s.firstUserText ?? "New conversation"}
                        </span>
                        <span className="text-xs text-slate-500">
                          {formatDate(s.startedAt)} · {s.messageCount} msgs
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          );
        })}

        <button
          type="button"
          onClick={onAddLanguage}
          disabled={busy}
          className="w-full rounded-md px-2 py-2 text-left text-sm text-slate-600 hover:bg-slate-100 disabled:opacity-50"
        >
          + Add a language
        </button>
      </nav>

      <div className="flex gap-1 border-t border-slate-200 px-2 py-2">
        {(["progress", "models"] as const).map((p) => (
          <button
            key={p}
            type="button"
            onClick={() => onOpenPage(p)}
            disabled={busy}
            className={`flex-1 rounded-md px-3 py-2 text-sm font-medium disabled:opacity-50 ${
              page === p ? "bg-indigo-50 text-indigo-900" : "text-slate-700 hover:bg-slate-100"
            }`}
          >
            {p === "progress" ? "Progress" : "Models"}
          </button>
        ))}
      </div>
    </aside>
  );
}

function formatDate(iso: string): string {
  const d = new Date(iso);
  const sameDay = d.toDateString() === new Date().toDateString();
  return sameDay
    ? d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleDateString([], { month: "short", day: "numeric" });
}
