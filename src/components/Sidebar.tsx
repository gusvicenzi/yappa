import type { SessionListItem } from "../lib/ipc";

/** Pages the sidebar can open in the main area. */
export type Page = "progress" | "models";

interface Props {
  sessions: SessionListItem[];
  activeId: string | null;
  onSelect: (id: string) => void;
  onNew: () => void;
  onOpenSettings: () => void;
  onOpenPage: (page: Page) => void;
  /** The page showing, if any (no session is highlighted then). */
  page: Page | null;
  busy: boolean;
}

export function Sidebar({
  sessions,
  activeId,
  onSelect,
  onNew,
  onOpenSettings,
  onOpenPage,
  page,
  busy,
}: Props) {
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

      <div className="px-3 pb-3">
        <button
          type="button"
          onClick={onNew}
          disabled={busy}
          className="w-full rounded-md bg-indigo-600 px-3 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
        >
          New conversation
        </button>
        {(["progress", "models"] as const).map((p) => (
          <button
            key={p}
            type="button"
            onClick={() => onOpenPage(p)}
            disabled={busy}
            className={`mt-2 w-full rounded-md px-3 py-2 text-left text-sm font-medium disabled:opacity-50 ${
              page === p ? "bg-indigo-50 text-indigo-900" : "text-slate-700 hover:bg-slate-100"
            }`}
          >
            {p === "progress" ? "Progress" : "Models"}
          </button>
        ))}
      </div>

      <nav className="flex-1 overflow-y-auto px-2 pb-4">
        {sessions.length === 0 && (
          <p className="px-2 py-4 text-sm text-slate-500">No conversations yet.</p>
        )}
        <ul className="space-y-0.5">
          {sessions.map((s) => (
            <li key={s.id}>
              <button
                type="button"
                onClick={() => onSelect(s.id)}
                className={`w-full rounded-md px-2 py-2 text-left text-sm ${
                  s.id === activeId && !page ? "bg-indigo-50 text-indigo-900" : "hover:bg-slate-100"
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
      </nav>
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
