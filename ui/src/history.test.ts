import { afterEach, describe, expect, it } from "vitest";
import type { HistoryEntry } from "./api";
import { dayLabel, filterEntries, groupByDay, timeLabel } from "./history";
import { setLanguage } from "./i18n";

const at = (y: number, mo: number, d: number, h = 12, mi = 0) => new Date(y, mo - 1, d, h, mi).getTime();
const entry = (id: string, created_at: number, source_text = "x", output = "y", starred = false): HistoryEntry => ({
  id, created_at, source_text, output, source: "en", target: "zh-Hans", engine: "google-free", starred, from_picture: false,
});

describe("timeLabel", () => {
  it("is 24-hour and zero-padded", () => {
    expect(timeLabel(at(2026, 12, 9, 14, 2))).toBe("14:02");
    expect(timeLabel(at(2026, 12, 9, 9, 5))).toBe("09:05");
  });
});

describe("dayLabel", () => {
  const now = at(2026, 12, 9, 14, 2);
  it("says Today and Yesterday by calendar date", () => {
    expect(dayLabel(at(2026, 12, 9, 0, 0), now)).toBe("Today");
    expect(dayLabel(at(2026, 12, 8, 23, 59), now)).toBe("Yesterday");
  });
  it("uses a weekday and date otherwise, with the year when not the current one", () => {
    expect(dayLabel(at(2026, 12, 7), now)).toBe("Mon, Dec 7");
    expect(dayLabel(at(2025, 12, 7), now)).toBe("Sun, Dec 7, 2025");
  });
});

describe("filterEntries", () => {
  const list = [
    entry("a", 3, "Hello world", "你好", true),
    entry("b", 2, "cache", "缓存"),
    entry("c", 1, "bye", "再见"),
  ];
  it("matches source or output, trimmed and case-insensitive", () => {
    expect(filterEntries(list, "  hello ", false).map((e) => e.id)).toEqual(["a"]);
    expect(filterEntries(list, "缓存", false).map((e) => e.id)).toEqual(["b"]);
  });
  it("an empty query returns all, in order", () => {
    expect(filterEntries(list, "  ", false).map((e) => e.id)).toEqual(["a", "b", "c"]);
  });
  it("uses a caller-supplied search key instead of lowercasing the text itself", () => {
    const keys = new Map(list.map((e) => [e.id, e.id === "c" ? "needle" : "other"]));
    expect(filterEntries(list, "needle", false, (e) => keys.get(e.id)!).map((e) => e.id)).toEqual(["c"]);
  });
  it("starredOnly keeps starred entries", () => {
    expect(filterEntries(list, "", true).map((e) => e.id)).toEqual(["a"]);
  });
});

describe("groupByDay", () => {
  const now = at(2026, 12, 9, 14, 2);
  it("groups consecutive entries by day label in input order", () => {
    const list = [entry("a", at(2026, 12, 9, 13)), entry("b", at(2026, 12, 9, 9)), entry("c", at(2026, 12, 8, 20)), entry("d", at(2026, 12, 7))];
    const g = groupByDay(list, now);
    expect(g.map((x) => x.label)).toEqual(["Today", "Yesterday", "Mon, Dec 7"]);
    expect(g.map((x) => x.entries.map((e) => e.id))).toEqual([["a", "b"], ["c"], ["d"]]);
  });
  it("gives no groups for no entries", () => {
    expect(groupByDay([], now)).toEqual([]);
  });
});

describe("dayLabel in Chinese", () => {
  afterEach(() => setLanguage("en"));
  const now = at(2026, 12, 9, 14, 2);
  it("says 今天 and 昨天, and dates the Chinese way", () => {
    setLanguage("zh-Hans");
    expect(dayLabel(at(2026, 12, 9, 0, 0), now)).toBe("今天");
    expect(dayLabel(at(2026, 12, 8, 23, 59), now)).toBe("昨天");
    expect(dayLabel(at(2026, 12, 7), now)).toBe("12月7日周一");
    expect(dayLabel(at(2025, 12, 7), now)).toBe("2025年12月7日周日");
  });
});
