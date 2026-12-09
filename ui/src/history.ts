// Pure helpers for the History page: filtering and grouping by local calendar day.
import type { HistoryEntry } from "./api";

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
  if (dayStart(ts) === today.getTime()) return "Today";
  if (dayStart(ts) === new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1).getTime()) return "Yesterday";
  const d = new Date(ts);
  return d.toLocaleDateString("en-US", {
    weekday: "short", month: "short", day: "numeric",
    ...(d.getFullYear() !== today.getFullYear() ? { year: "numeric" as const } : {}),
  });
}

export function filterEntries(entries: HistoryEntry[], query: string, starredOnly: boolean): HistoryEntry[] {
  const q = query.trim().toLowerCase();
  return entries.filter(
    (e) => (!starredOnly || e.starred) && (q === "" || e.source_text.toLowerCase().includes(q) || e.output.toLowerCase().includes(q)),
  );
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
