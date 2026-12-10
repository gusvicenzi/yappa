import { useEffect, useState, type ReactNode } from "react";
import { locale, useMessages } from "../i18n";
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
  /** Archive (`true`) or bring back (`false`) a conversation. */
  onArchive: (id: string, archived: boolean) => void;
  /** Delete a conversation for good (the row asks first). */
  onDelete: (id: string) => void;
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
  onArchive,
  onDelete,
  onNew,
  onActivate,
  onAddLanguage,
  onOpenSettings,
  onOpenPage,
  page,
  busy,
}: Props) {
  const t = useMessages().sidebar;
  const [isSectionOpen, toggle, reveal] = useOpenSections(activeLang);
  /** Languages whose archived conversations are showing. */
  const [showArchived, setShowArchived] = useState<Record<string, boolean>>({});

  return (
    <aside className="flex w-64 shrink-0 flex-col border-r border-slate-200 bg-white">
      <div className="flex items-center justify-between px-4 pt-4 pb-3">
        <span className="text-lg font-semibold tracking-tight">{"Yappa"}</span>
        <button
          type="button"
          onClick={onOpenSettings}
          className="rounded-md px-2 py-1 text-sm text-slate-600 hover:bg-slate-100"
        >
          {t.settings}
        </button>
      </div>

      <nav className="flex-1 space-y-1 overflow-y-auto px-2 pb-4">
        {languages.map((lang) => {
          const code = lang.targetLang;
          const isActive = code === activeLang;
          const isOpen = isSectionOpen(code);
          const inLang = sessions.filter((s) => s.targetLang === code);
          const items = inLang.filter((s) => !s.archivedAt);
          const archived = inLang.filter((s) => s.archivedAt);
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
                  aria-label={isOpen ? t.collapse(lang.view.name) : t.expand(lang.view.name)}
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
                  aria-label={t.newConversationIn(lang.view.inSentence)}
                  title={t.newConversationIn(lang.view.inSentence)}
                  className="mx-1 rounded px-1.5 text-lg leading-7 text-slate-500 hover:bg-white hover:text-indigo-700 disabled:opacity-50"
                >
                  +
                </button>
              </div>

              {isOpen && (
                <ul className="mt-0.5 mb-2 space-y-0.5 pl-3">
                  {items.length === 0 && (
                    <li className="px-2 py-1.5 text-xs text-slate-500">{t.noConversations}</li>
                  )}
                  {items.map((s) => (
                    <SessionRow
                      key={s.id}
                      session={s}
                      selected={s.id === activeId && !page}
                      busy={busy}
                      onSelect={onSelect}
                      onArchive={onArchive}
                      onDelete={onDelete}
                    />
                  ))}
                  {archived.length > 0 && (
                    <li>
                      <button
                        type="button"
                        onClick={() => setShowArchived((a) => ({ ...a, [code]: !a[code] }))}
                        aria-expanded={!!showArchived[code]}
                        className="w-full rounded-md px-2 py-1 text-left text-xs text-slate-500 hover:bg-slate-100"
                      >
                        {showArchived[code] ? t.hideArchived : t.archived(archived.length)}
                      </button>
                    </li>
                  )}
                  {showArchived[code] &&
                    archived.map((s) => (
                      <SessionRow
                        key={s.id}
                        session={s}
                        selected={s.id === activeId && !page}
                        busy={busy}
                        onSelect={onSelect}
                        onArchive={onArchive}
                        onDelete={onDelete}
                      />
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
          {t.addLanguage}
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
            {p === "progress" ? t.progress : t.models}
          </button>
        ))}
      </div>
    </aside>
  );
}

/** One conversation, with Archive and Delete shown on hover. */
function SessionRow({
  session: s,
  selected,
  busy,
  onSelect,
  onArchive,
  onDelete,
}: {
  session: SessionListItem;
  selected: boolean;
  busy: boolean;
  onSelect: (id: string) => void;
  onArchive: (id: string, archived: boolean) => void;
  onDelete: (id: string) => void;
}) {
  const t = useMessages().sidebar;
  const [confirming, setConfirming] = useState(false);
  const title = s.firstUserText ?? t.newConversation;

  if (confirming) {
    return (
      <li className="space-y-1.5 rounded-md bg-red-50 px-2 py-1.5 text-sm">
        <p className="text-red-900">{t.confirmDelete}</p>
        <div className="flex gap-1.5">
          <button
            type="button"
            onClick={() => {
              setConfirming(false);
              onDelete(s.id);
            }}
            className="rounded bg-red-600 px-2 py-0.5 text-xs font-medium text-white hover:bg-red-700"
          >
            {t.delete}
          </button>
          <button
            type="button"
            autoFocus
            onClick={() => setConfirming(false)}
            className="rounded px-2 py-0.5 text-xs text-slate-700 hover:bg-white"
          >
            {t.cancel}
          </button>
        </div>
      </li>
    );
  }

  const archived = !!s.archivedAt;
  return (
    <li
      className={`group relative rounded-md ${
        selected ? "bg-indigo-100/70 text-indigo-900" : "hover:bg-slate-100"
      }`}
    >
      <button
        type="button"
        onClick={() => onSelect(s.id)}
        className={`w-full px-2 py-1.5 text-left text-sm ${archived ? "text-slate-500" : ""}`}
      >
        <span className="line-clamp-1 pr-12 font-medium">{title}</span>
        <span className="text-xs text-slate-500">
          {formatDate(s.startedAt)} · {t.messages(s.messageCount)}
        </span>
      </button>
      <div className="absolute top-1 right-1 hidden gap-0.5 group-focus-within:flex group-hover:flex">
        <IconButton
          label={archived ? t.unarchive(title) : t.archive(title)}
          disabled={busy}
          onClick={() => onArchive(s.id, !archived)}
        >
          {archived ? <UnarchiveIcon /> : <ArchiveIcon />}
        </IconButton>
        <IconButton
          label={t.deleteTitle(title)}
          disabled={busy}
          danger
          onClick={() => setConfirming(true)}
        >
          <TrashIcon />
        </IconButton>
      </div>
    </li>
  );
}

function IconButton({
  label,
  disabled,
  danger,
  onClick,
  children,
}: {
  label: string;
  disabled: boolean;
  danger?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
      className={`rounded p-1 text-slate-500 hover:bg-white disabled:opacity-40 ${
        danger ? "hover:text-red-600" : "hover:text-indigo-700"
      }`}
    >
      {children}
    </button>
  );
}

const iconProps = {
  width: 14,
  height: 14,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 2,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
};

function ArchiveIcon() {
  return (
    <svg {...iconProps}>
      <rect x="3" y="4" width="18" height="5" rx="1" />
      <path d="M5 9v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9M10 13h4" />
    </svg>
  );
}

function UnarchiveIcon() {
  return (
    <svg {...iconProps}>
      <rect x="3" y="4" width="18" height="5" rx="1" />
      <path d="M5 9v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9M12 18v-6M9.5 14.5 12 12l2.5 2.5" />
    </svg>
  );
}

function TrashIcon() {
  return (
    <svg {...iconProps}>
      <path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1l1-12M9 7V4h6v3" />
    </svg>
  );
}

function formatDate(iso: string): string {
  const d = new Date(iso);
  const sameDay = d.toDateString() === new Date().toDateString();
  return sameDay
    ? d.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleDateString(locale(), { month: "short", day: "numeric" });
}
