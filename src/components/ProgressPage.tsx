import { useEffect, useState, type ReactNode } from "react";
import { locale, useMessages } from "../i18n";
import { mistakeDescription } from "../i18n/catalog";
import { api, errorMessage, type PatternStatus, type ProgressSummary } from "../lib/ipc";
import { Flag } from "./flags/Flag";
import type { SidebarLanguage } from "./Sidebar";

/** Days shown in the practice chart. Matches the backend's window. */
const CHART_DAYS = 30;

/** Progress for one language; the tab strip switches the active language. */
export function ProgressPage({
  targetLang,
  languages,
  onSelectLanguage,
}: {
  targetLang: string;
  languages: SidebarLanguage[];
  onSelectLanguage: (lang: string) => void;
}) {
  const t = useMessages().progress;
  const [data, setData] = useState<ProgressSummary | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .getProgressSummary(targetLang)
      .then(setData)
      .catch((e: unknown) => setError(errorMessage(e)));
  }, [targetLang]);

  const name = languages.find((l) => l.targetLang === targetLang)?.view.inSentence ?? targetLang;
  return (
    <div className="flex-1 overflow-y-auto">
      <div className="mx-auto flex max-w-3xl flex-col gap-6 px-6 py-8">
        <h1 className="text-2xl font-semibold tracking-tight">{t.title(name)}</h1>
        {languages.length > 1 && (
          <div role="tablist" aria-label={t.languageTabs} className="flex flex-wrap gap-2">
            {languages.map((l) => {
              const selected = l.targetLang === targetLang;
              return (
                <button
                  key={l.targetLang}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  onClick={() => onSelectLanguage(l.targetLang)}
                  className={`flex items-center gap-2 rounded-full border px-3 py-1.5 text-sm ${
                    selected
                      ? "border-indigo-500 bg-indigo-50 text-indigo-900"
                      : "border-slate-200 bg-white hover:bg-slate-50"
                  }`}
                >
                  <Flag flag={l.view.flag} code={l.targetLang} />
                  {l.view.name}
                  <span className="text-xs text-slate-500">{l.cefrLevel}</span>
                </button>
              );
            })}
          </div>
        )}
        <ProgressBody data={data} error={error} targetLang={targetLang} />
      </div>
    </div>
  );
}

function ProgressBody({
  data,
  error,
  targetLang,
}: {
  data: ProgressSummary | null;
  error: string | null;
  targetLang: string;
}) {
  const t = useMessages().progress;
  if (error) {
    return (
      <p className="rounded-md border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700">
        {error}
      </p>
    );
  }
  if (!data) return <p className="text-sm text-slate-500">{t.loading}</p>;

  const { totals } = data;
  if (totals.messages === 0) {
    return (
      <div className="flex flex-col items-center gap-2 p-8 text-center">
        <h2 className="text-xl font-semibold">{t.emptyTitle}</h2>
        <p className="max-w-md text-slate-600">{t.emptyBody}</p>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-8">
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-5">
        <Stat label={t.stats.sessions} value={totals.sessions} />
        <Stat label={t.stats.messages} value={totals.messages} />
        <Stat label={t.stats.corrections} value={totals.corrections} />
        <Stat label={t.stats.words} value={totals.words} />
        <Stat label={t.stats.mastered} value={totals.patternsMastered} />
      </div>

      <Section title={t.perDay} note={t.lastDays(CHART_DAYS)}>
        <PracticeChart sessions={data.recentSessions} />
      </Section>

      <Section title={t.mistakes} note={t.mostFrequent}>
        {data.patterns.length === 0 ? (
          <Empty>{t.noMistakes}</Empty>
        ) : (
          <PatternList patterns={data.patterns} targetLang={targetLang} />
        )}
      </Section>

      <Section title={t.topics}>
        {data.topics.length === 0 ? (
          <Empty>{t.topicsLater}</Empty>
        ) : (
          <ul className="flex flex-wrap gap-2">
            {data.topics.map((topic) => (
              <li
                key={topic.name}
                className="rounded-full border border-slate-200 bg-white px-3 py-1 text-sm"
              >
                {topic.name}
                <span className="ml-1.5 text-xs text-slate-500">{topic.mentions}</span>
              </li>
            ))}
          </ul>
        )}
      </Section>

      <Section title={t.words} note={t.newestFirst}>
        {data.recentWords.length === 0 ? (
          <Empty>{t.wordsLater}</Empty>
        ) : (
          <ul className="flex flex-wrap gap-1.5">
            {data.recentWords.map((w) => (
              <li
                key={w.lemma}
                className="rounded-md bg-slate-100 px-2 py-0.5 text-sm text-slate-800"
              >
                {w.lemma}
                {w.timesMisused > 0 && (
                  <span className="ml-1 text-xs text-amber-700">{t.mixedUp(w.timesMisused)}</span>
                )}
              </li>
            ))}
          </ul>
        )}
      </Section>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: number }) {
  return (
    <div className="rounded-lg border border-slate-200 bg-white px-4 py-3">
      <div className="text-2xl font-semibold tabular-nums">{value}</div>
      <div className="text-xs text-slate-500">{label}</div>
    </div>
  );
}

function Section({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="mb-3 text-sm font-medium text-slate-700">
        {title}
        {note && <span className="ml-2 font-normal text-slate-400">{note}</span>}
      </h2>
      {children}
    </section>
  );
}

function Empty({ children }: { children: ReactNode }) {
  return <p className="text-sm text-slate-500">{children}</p>;
}

const STATUS: Record<PatternStatus, { icon: string; style: string }> = {
  active: { icon: "●", style: "bg-slate-100 text-slate-700" },
  improving: { icon: "↗", style: "bg-sky-50 text-sky-800" },
  mastered: { icon: "✓", style: "bg-emerald-50 text-emerald-800" },
};

function PatternList({
  patterns,
  targetLang,
}: {
  patterns: ProgressSummary["patterns"];
  targetLang: string;
}) {
  const t = useMessages().progress;
  const max = Math.max(...patterns.map((p) => p.occurrences));
  return (
    <ul className="divide-y divide-slate-100 rounded-lg border border-slate-200 bg-white">
      {patterns.map((p) => {
        const status = STATUS[p.status];
        return (
          <li key={p.key} className="flex items-center gap-4 px-4 py-3">
            <div className="min-w-0 flex-1">
              <div className="text-sm text-slate-900">
                {mistakeDescription(targetLang, p.key, p.description)}
              </div>
              <div className="mt-1.5 flex items-center gap-2">
                {/* Thin magnitude bar; the count beside it carries the value. */}
                <div className="h-1.5 w-32 rounded-full bg-slate-100">
                  <div
                    className="h-1.5 rounded-full bg-indigo-500"
                    style={{ width: `${(p.occurrences / max) * 100}%` }}
                  />
                </div>
                <span className="text-xs text-slate-500 tabular-nums">
                  {t.times(p.occurrences)}
                </span>
              </div>
            </div>
            <span
              className={`flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium ${status.style}`}
            >
              <span aria-hidden>{status.icon}</span>
              {t.status[p.status]}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

interface Day {
  date: Date;
  sessions: number;
  messages: number;
}

/** The last `CHART_DAYS` local days, with sessions/messages per day. */
function bucketByDay(sessions: ProgressSummary["recentSessions"]): Day[] {
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const days: Day[] = [];
  for (let i = CHART_DAYS - 1; i >= 0; i--) {
    const date = new Date(today);
    date.setDate(today.getDate() - i);
    days.push({ date, sessions: 0, messages: 0 });
  }
  for (const s of sessions) {
    const d = new Date(s.startedAt);
    d.setHours(0, 0, 0, 0);
    const day = days.find((x) => x.date.getTime() === d.getTime());
    if (day) {
      day.sessions += 1;
      day.messages += s.messages;
    }
  }
  return days;
}

const fmtDay = (d: Date) => d.toLocaleDateString(locale(), { month: "short", day: "numeric" });

/** Single-series bar chart: learner messages per local day. */
function PracticeChart({ sessions }: { sessions: ProgressSummary["recentSessions"] }) {
  const t = useMessages().progress;
  const [hover, setHover] = useState<number | null>(null);
  const days = bucketByDay(sessions);
  const max = Math.max(1, ...days.map((d) => d.messages));
  const height = 120;
  const hovered = hover === null ? null : days[hover];

  return (
    <div className="rounded-lg border border-slate-200 bg-white px-4 pt-4 pb-2">
      <div className="relative">
        <div className="mb-1 text-xs text-slate-400 tabular-nums">{max}</div>
        <div
          role="img"
          aria-label={t.chartLabel(CHART_DAYS, max)}
          className="relative flex items-end gap-0.5 border-b border-slate-300"
          style={{ height }}
          onMouseLeave={() => setHover(null)}
        >
          {/* Recessive gridline at the max value. */}
          <div className="pointer-events-none absolute inset-x-0 top-0 border-t border-dashed border-slate-200" />
          {days.map((d, i) => (
            // The hit target is the whole column, not just the bar.
            <div
              key={d.date.getTime()}
              className="flex h-full flex-1 items-end"
              onMouseEnter={() => setHover(i)}
            >
              {d.messages > 0 && (
                <div
                  className={`w-full rounded-t ${hover === i ? "bg-indigo-700" : "bg-indigo-500"}`}
                  style={{ height: `${(d.messages / max) * 100}%` }}
                />
              )}
            </div>
          ))}
        </div>
        {hovered && hover !== null && (
          <div
            role="tooltip"
            className="pointer-events-none absolute top-0 z-10 -translate-x-1/2 rounded bg-slate-900 px-2 py-1 text-xs whitespace-nowrap text-white shadow"
            style={{ left: `${((hover + 0.5) / days.length) * 100}%` }}
          >
            <div className="font-medium">{fmtDay(hovered.date)}</div>
            {hovered.sessions === 0
              ? t.noPractice
              : t.dayDetail(hovered.messages, hovered.sessions)}
          </div>
        )}
      </div>
      <div className="mt-1 flex justify-between text-xs text-slate-400">
        <span>{fmtDay(days[0].date)}</span>
        <span>{fmtDay(days[Math.floor(days.length / 2)].date)}</span>
        <span>{t.today}</span>
      </div>
    </div>
  );
}
