// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { HistoryEntry } from "./api";

const mk = (id: string, created_at: number, source_text: string, output: string, starred = false): HistoryEntry => ({
  id, created_at, source_text, output, source: "en", target: "zh-Hans", engine: "google-free", starred, from_picture: false,
});
const now = Date.now();
const day = 86_400_000;
const entries = [
  mk("a", now, "Hello world", "你好世界"),
  mk("b", now - 1000, "Cache it", "缓存它", true),
  mk("c", now - 3 * day, "Goodbye", "再见"),
];

vi.mock("./api", () => ({
  listHistory: vi.fn(),
  starHistory: vi.fn(async () => undefined),
  deleteHistory: vi.fn(async () => undefined),
}));
import * as api from "./api";
import { isHistoryOpen, openHistory } from "./history-view";
import { setLanguage } from "./i18n";

const flush = async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
};
const q = <T extends Element>(s: string) => document.querySelector<T>(s)!;
const rows = () => [...document.querySelectorAll<HTMLElement>('[role="option"]')];
const press = (target: Element, k: string, init: KeyboardEventInit = {}) =>
  target.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...init }));
const search = () => q<HTMLInputElement>("input[type=search], input.search");
const type = (v: string) => {
  search().value = v;
  search().dispatchEvent(new Event("input", { bubbles: true }));
};

let onOpen: ReturnType<typeof vi.fn<(e: HistoryEntry) => void>>;
let closed: Promise<void>;
const open = async () => {
  closed = openHistory({ onOpen });
  await flush();
};

beforeEach(() => {
  document.body.innerHTML = '<header class="bar"></header>';
  vi.mocked(api.listHistory).mockResolvedValue(entries.map((e) => ({ ...e })));
  vi.mocked(api.starHistory).mockClear().mockResolvedValue(undefined);
  vi.mocked(api.deleteHistory).mockClear().mockResolvedValue(undefined);
  onOpen = vi.fn();
});
afterEach(async () => {
  if (isHistoryOpen()) {
    press(document.body, "Escape");
    await closed;
  }
});

describe("history view", () => {
  it("renders title, focused search, day headings and entries with the first selected", async () => {
    await open();
    expect(q("h2").textContent).toBe("History");
    expect(search().placeholder).toBe("Search");
    expect(document.activeElement).toBe(search());
    expect([...document.querySelectorAll("h3")].map((h) => h.textContent)).toEqual(["Today", expect.any(String)]);
    expect(rows()).toHaveLength(3);
    expect(rows()[0].getAttribute("aria-selected")).toBe("true");
    expect(rows()[1].getAttribute("aria-selected")).toBe("false");
    expect(q(".history-panel").getAttribute("role")).toBe("dialog");
    expect(q(".overlay").hasAttribute("data-tauri-drag-region")).toBe(true);
  });

  it("rows from a picture show a picture icon before the time", async () => {
    vi.mocked(api.listHistory).mockResolvedValue([{ ...mk("p", now, "From a picture", "来自图片"), from_picture: true }, mk("t", now - 1000, "Typed", "打字")]);
    await open();
    const [pic, typed] = rows();
    const icon = pic.querySelector('[aria-label="From a picture"]')!;
    expect(icon).not.toBeNull();
    expect(icon.tagName.toLowerCase()).toBe("svg");
    expect(icon.getAttribute("role")).toBe("img");
    const time = pic.querySelector(".time")!;
    expect(time.firstChild).toBe(icon);
    expect(time.textContent).toMatch(/^\d\d:\d\d$/);
    expect(typed.querySelector('[aria-label="From a picture"]')).toBeNull();
  });

  it("filters live and shows empty states", async () => {
    await open();
    type("缓存");
    expect(rows()).toHaveLength(1);
    type("zzz");
    expect(q(".history-panel").textContent).toContain("No matches");
    type("");
    expect(rows()).toHaveLength(3);
    const star = q<HTMLButtonElement>("button[aria-pressed]");
    expect(star.textContent).toBe("★ only");
    star.click();
    expect(star.getAttribute("aria-pressed")).toBe("true");
    expect(rows()).toHaveLength(1);
  });

  it("shows the empty-state text with no entries", async () => {
    vi.mocked(api.listHistory).mockResolvedValue([]);
    await open();
    expect(q(".history-panel").textContent).toContain("No saved translations yet. Press Ctrl+Enter to translate and save.");
  });

  it("arrows move selection and focus; from search, down focuses the selected entry", async () => {
    await open();
    press(search(), "ArrowDown");
    expect(document.activeElement).toBe(rows()[0]);
    expect(rows()[0].getAttribute("aria-selected")).toBe("true");
    press(rows()[0], "ArrowDown");
    expect(document.activeElement).toBe(rows()[1]);
    expect(rows()[1].getAttribute("aria-selected")).toBe("true");
    press(rows()[1], "ArrowUp");
    expect(document.activeElement).toBe(rows()[0]);
  });

  it("Enter in search or on an entry opens the selected entry and closes", async () => {
    await open();
    press(search(), "ArrowDown");
    press(rows()[0], "ArrowDown");
    press(rows()[1], "Enter");
    expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ id: "b" }));
    await closed;
    expect(document.querySelector(".history-panel")).toBeNull();
  });

  it("Enter in the search box opens the selected entry; a click opens the clicked one", async () => {
    await open();
    press(search(), "Enter");
    expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ id: "a" }));
    await closed;
    await open();
    rows()[2].click();
    expect(onOpen).toHaveBeenLastCalledWith(expect.objectContaining({ id: "c" }));
  });

  it("Ctrl+S toggles the selected entry's star; the star button toggles its own", async () => {
    await open();
    press(search(), "s", { ctrlKey: true });
    await flush();
    expect(api.starHistory).toHaveBeenCalledWith("a", true);
    expect(rows()[0].querySelector("button")!.getAttribute("aria-label")).toBe("Unstar");
    rows()[1].querySelector<HTMLButtonElement>('button[aria-label="Unstar"]')!.click();
    await flush();
    expect(api.starHistory).toHaveBeenLastCalledWith("b", false);
    expect(rows()[1].querySelector("button")!.getAttribute("aria-label")).toBe("Star");
  });

  it("Delete on a focused entry deletes it; in the search box it only edits text", async () => {
    await open();
    press(search(), "Delete");
    press(search(), "Backspace");
    expect(api.deleteHistory).not.toHaveBeenCalled();
    press(search(), "ArrowDown");
    press(rows()[0], "Delete");
    await flush();
    expect(api.deleteHistory).toHaveBeenCalledWith("a");
    expect(rows()).toHaveLength(2);
    rows()[0].querySelector<HTMLButtonElement>('button[aria-label="Delete"]')!.click();
    await flush();
    expect(api.deleteHistory).toHaveBeenLastCalledWith("b");
    expect(rows()).toHaveLength(1);
  });

  it("a failed star shows an alert and leaves the star unchanged", async () => {
    vi.mocked(api.starHistory).mockRejectedValue("disk full");
    await open();
    press(search(), "s", { ctrlKey: true });
    await flush();
    expect(q('[role="alert"]').textContent).toBe("Couldn't update history: disk full");
    expect(rows()[0].querySelector("button")!.getAttribute("aria-label")).toBe("Star");
  });

  it("a quick second Ctrl+S does not flip the display away from what was stored", async () => {
    await open();
    press(search(), "s", { ctrlKey: true });
    press(search(), "s", { ctrlKey: true });
    await flush();
    expect(api.starHistory).toHaveBeenCalledTimes(1);
    expect(api.starHistory).toHaveBeenCalledWith("a", true);
    expect(rows()[0].querySelector("button")!.getAttribute("aria-label")).toBe("Unstar");
    press(search(), "s", { ctrlKey: true });
    await flush();
    expect(api.starHistory).toHaveBeenLastCalledWith("a", false);
    expect(rows()[0].querySelector("button")!.getAttribute("aria-label")).toBe("Star");
  });

  it("Delete auto-repeat deletes once and removes no other row", async () => {
    await open();
    press(search(), "ArrowDown");
    press(rows()[0], "Delete");
    press(rows()[0], "Delete");
    await flush();
    expect(api.deleteHistory).toHaveBeenCalledTimes(1);
    expect(rows().map((r) => r.dataset.id)).toEqual(["b", "c"]);
  });

  it("a failed delete leaves the row and shows an alert", async () => {
    vi.mocked(api.deleteHistory).mockRejectedValue("disk full");
    await open();
    rows()[0].querySelector<HTMLButtonElement>('button[aria-label="Delete"]')!.click();
    await flush();
    expect(rows()).toHaveLength(3);
    expect(q('[role="alert"]').textContent).toBe("Couldn't update history: disk full");
  });

  it("up arrow in the search box also focuses the selected entry without moving the selection", async () => {
    await open();
    press(search(), "ArrowUp");
    expect(document.activeElement).toBe(rows()[0]);
    expect(rows()[0].getAttribute("aria-selected")).toBe("true");
  });

  it("rows carry only a prefix of a very long entry, and search still finds text beyond it", async () => {
    const long = "x".repeat(5000) + " needle";
    vi.mocked(api.listHistory).mockResolvedValue([mk("L", now, long, long)]);
    await open();
    expect(q(".src").textContent!.length).toBeLessThanOrEqual(300);
    expect(q(".out").textContent!.length).toBeLessThanOrEqual(300);
    type("NEEDLE");
    expect(rows()).toHaveLength(1);
  });

  it("Esc closes, resolves the promise and clears the open flag", async () => {
    await open();
    expect(isHistoryOpen()).toBe(true);
    press(document.body, "Escape");
    await closed;
    expect(isHistoryOpen()).toBe(false);
    expect(document.querySelector(".overlay")).toBeNull();
  });

  it("renders entry text as text, not markup", async () => {
    vi.mocked(api.listHistory).mockResolvedValue([mk("x", now, "<b>hi</b>", "<img src=x>")]);
    await open();
    expect(document.querySelector(".history-panel b, .history-panel img")).toBeNull();
    expect(q(".src").textContent).toBe("<b>hi</b>");
  });
});

describe("history view in Chinese", () => {
  beforeEach(() => setLanguage("zh-Hans"));
  afterEach(() => setLanguage("en"));

  it("titles, search, day headings, buttons and the no-match line are Chinese", async () => {
    await open();
    expect(q(".history-panel h2").textContent).toBe("历史记录");
    expect(q(".history-panel").getAttribute("aria-label")).toBe("历史记录");
    expect(search().placeholder).toBe("搜索");
    expect(search().getAttribute("aria-label")).toBe("搜索历史记录");
    expect([...document.querySelectorAll(".history-list h3")].map((h) => h.textContent)[0]).toBe("今天");
    expect(q(".star-filter").textContent).toBe("只看 ★");
    expect(rows()[0].querySelector(".del")!.getAttribute("aria-label")).toBe("删除");
    expect(rows()[1].querySelector(".star")!.getAttribute("aria-label")).toBe("取消收藏");
    type("zzzz-nothing");
    expect(q(".history-list .empty").textContent).toBe("没有匹配的记录");
  });

  it("the empty state is Chinese", async () => {
    vi.mocked(api.listHistory).mockResolvedValue([]);
    await open();
    expect(q(".history-list .empty").textContent).toBe("还没有保存的翻译。按 Ctrl+Enter 即可翻译并保存。");
  });
});
