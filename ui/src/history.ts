// Pure helpers for the History page: filtering and grouping by local calendar day.
import type { HistoryEntry } from "./api";
import { currentLanguage, t } from "./i18n";

const pad = (n: number) => String(n).padStart(2, "0");

export function timeLabel(ts: number): string {
  const d = new Date(ts);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const dayStart = (ts: number) => {
  const d = new Date(ts);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
};

export function dayLabel(ts: number, now: number): string {
  const today = new Date(dayStart(now));
  if (dayStart(ts) === today.getTime()) return t("history.today");
  if (dayStart(ts) === new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1).getTime()) return t("history.yesterday");
  const d = new Date(ts);
  // "Mon, Dec 7" or "12月7日周一", in the interface language.
  return d.toLocaleDateString(currentLanguage() === "zh-Hans" ? "zh-CN" : "en-US", {
    weekday: "short", month: "short", day: "numeric",
    ...(d.getFullYear() !== today.getFullYear() ? { year: "numeric" as const } : {}),
  });
}

/** Lowercased source and output joined, for matching; compute once per entry and reuse. */
export const searchKey = (e: HistoryEntry): string => `${e.source_text}\u0000${e.output}`.toLowerCase();

/** `keyOf` lets a caller cache the lowercased text instead of redoing it on every keystroke. */
export function filterEntries(
  entries: HistoryEntry[], query: string, starredOnly: boolean, keyOf: (e: HistoryEntry) => string = searchKey,
): HistoryEntry[] {
  const q = query.trim().toLowerCase();
  return entries.filter((e) => (!starredOnly || e.starred) && (q === "" || keyOf(e).includes(q)));
}

export function groupByDay(entries: HistoryEntry[], now: number): { label: string; entries: HistoryEntry[] }[] {
  const groups: { label: string; entries: HistoryEntry[] }[] = [];
  for (const e of entries) {
    const label = dayLabel(e.created_at, now);
    const last = groups[groups.length - 1];
    if (last && last.label === label) last.entries.push(e);
    else groups.push({ label, entries: [e] });
  }
  return groups;
}
