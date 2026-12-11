// @vitest-environment jsdom
// Startup and link handling in main.ts, against index.html with the Tauri API mocked.
/// <reference types="vite/client" />
import html from "../index.html?raw";
import css from "./styles.css?raw";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const settingsDto = {
  version: 1,
  rules: [{ source: "en", target: "zh-Hans" }],
  fallback_target: "en-US",
  fallback_target_alt: "zh-Hans",
  default_engine: "google-free",
  last_engine: null,
  debounce_ms: 700,
  claude_model: "claude-haiku-5-5",
  deepseek_model: "deepseek-chat",
  openai_profiles: [],
  proxy_url: null,
  auto_copy: true,
  theme_mode: "system",
  accent: "#0A64D6",
  ui_font: "",
  code_font: "",
  font_size: 15,
  layout: "stacked",
  clipboard_watch: false,
  clipboard_shortcut: "Ctrl+Alt+T",
  shortcut_error: null,
  keys_set: { claude: true },
};

const clipHandler = vi.hoisted(() => ({ current: (_text: string) => {} }));

vi.mock("./api", () => ({
  onTranslation: vi.fn(async () => () => {}),
  getSettings: vi.fn(async () => settingsDto),
  saveSettings: vi.fn(async () => undefined),
  listLanguages: vi.fn(async () => ({
    sources: [{ code: "en", name: "English" }, { code: "zh", name: "Chinese" }],
    targets: [{ tag: "zh-Hans", name: "Chinese (Simplified)", base: "zh" }, { tag: "en-US", name: "English (US)", base: "en" }],
  })),
  listEngines: vi.fn(async () => [
    { id: "google-free", name: "Google Translate (free)", hasKey: false, needsKey: false },
    { id: "claude", name: "Claude", hasKey: true, needsKey: true },
  ]),
  detect: vi.fn(async () => ({ top: "en", ranked: ["en"] })),
  resolve: vi.fn(async () => "zh-Hans"),
  translate: vi.fn(async () => undefined),
  cancel: vi.fn(async () => undefined),
  setLastEngine: vi.fn(async () => undefined),
  openExternal: vi.fn(async () => undefined),
  copyMarkdown: vi.fn(async () => undefined),
  copyFormatted: vi.fn(async () => undefined),
  listFonts: vi.fn(async () => ["Arial"]),
  setClipboardWatch: vi.fn(async () => undefined),
  onClipboardText: vi.fn(async (cb: (text: string) => void) => {
    clipHandler.current = cb;
    return () => {};
  }),
  onClipboardWatch: vi.fn(async () => () => {}),
  saveHistory: vi.fn(async () => ({})),
  listHistory: vi.fn(async () => []),
  starHistory: vi.fn(async () => undefined),
  deleteHistory: vi.fn(async () => undefined),
}));

// The window's focus and resize callbacks, as main.ts registered them.
let windowFocus: (e: { payload: boolean }) => void = () => {};
let windowResized: () => void = () => {};
const win = vi.hoisted(() => ({
  minimize: vi.fn(async () => undefined),
  close: vi.fn(async () => undefined),
  isMaximized: vi.fn(async () => false),
  toggleMaximize: vi.fn(async () => undefined),
  startResizeDragging: vi.fn(async (_dir: string) => undefined),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    ...win,
    onFocusChanged: vi.fn(async (cb: typeof windowFocus) => {
      windowFocus = cb;
      return () => {};
    }),
    onResized: vi.fn(async (cb: typeof windowResized) => {
      windowResized = cb;
      return () => {};
    }),
  }),
}));

import * as api from "./api";

const flush = async () => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

// matchMedia as a controllable "narrow" query: `setNarrow(true)` fires its change listeners.
let narrowNow = false;
const narrowListeners = new Set<() => void>();
const narrowMq = (q: string) =>
  ({
    media: q,
    get matches() {
      return narrowNow;
    },
    addEventListener: (_: string, cb: () => void) => narrowListeners.add(cb),
    removeEventListener: (_: string, cb: () => void) => narrowListeners.delete(cb),
  }) as unknown as MediaQueryList;
const setNarrow = (v: boolean) => {
  narrowNow = v;
  narrowListeners.forEach((cb) => cb());
};

let releaseSettings: () => void = () => {};
let startupSettingsReads = 0;
// The backend's progress events, as main.ts subscribed to them at startup.
let emitUpdate: Parameters<typeof api.onTranslation>[0] = () => {};
let emitClip: Parameters<typeof api.onClipboardText>[0] = () => {};
let emitWatch: Parameters<typeof api.onClipboardWatch>[0] = () => {};

/** Selectors that `@media (max-width: 760px)` hides with `display: none`. */
function narrowHidden(): string[] {
  const at = css.indexOf("@media (max-width: 760px)");
  expect(at, "narrow-width media rule").toBeGreaterThan(-1);
  const open = css.indexOf("{", at);
  let depth = 0;
  let end = open;
  for (; end < css.length; end++) {
    if (css[end] === "{") depth++;
    else if (css[end] === "}" && --depth === 0) break;
  }
  return [...css.slice(open + 1, end).matchAll(/([^{}]+)\{([^}]*)\}/g)]
    .filter((m) => /display:\s*none/.test(m[2]))
    .flatMap((m) => m[1].split(",").map((sel) => sel.trim()));
}

const UNAVAILABLE = "Google Translate (free) is unavailable right now — try again later or switch engine (Ctrl+E)";

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const key = (k: string, init: KeyboardEventInit = {}) =>
  window.dispatchEvent(new KeyboardEvent("keydown", { key: k, ctrlKey: true, bubbles: true, cancelable: true, ...init }));
// Replaces the input text the way a user would, then translates at once (Ctrl+Enter).
async function typeAndTranslate(text: string): Promise<void> {
  const input = byId<HTMLTextAreaElement>("input");
  for (const v of ["", text]) {
    input.value = v;
    input.dispatchEvent(new Event("input"));
  }
  key("Enter");
  await flush();
}

beforeAll(async () => {
  // jsdom has no scrollIntoView; quick jump scrolls the output highlight into view.
  Element.prototype.scrollIntoView = () => {};
  // A stored share outside the allowed range is clamped when restored.
  localStorage.setItem("translator.split", "90");
  // Narrow-window match, switchable by the tests below.
  window.matchMedia = ((q: string) => narrowMq(q)) as typeof window.matchMedia;
  document.body.innerHTML = html.slice(html.indexOf("<body>") + 6, html.indexOf("<script"));
  // As index.html has it: the card stays hidden until the saved theme is applied.
  document.documentElement.setAttribute("data-loading", "");
  // Hold startup inside its IPC round trips until the test has typed.
  vi.mocked(api.getSettings).mockImplementationOnce(
    () => new Promise((r) => (releaseSettings = () => r({ ...settingsDto, theme_mode: "dark", font_size: 16 } as unknown as api.SettingsDto))),
  );
  await import("./main");
  startupSettingsReads = vi.mocked(api.getSettings).mock.calls.length;
  emitUpdate = vi.mocked(api.onTranslation).mock.calls[0][0];
  // Subscribed only once startup has finished.
  emitClip = (text) => clipHandler.current(text);
  emitWatch = vi.mocked(api.onClipboardWatch).mock.calls[0][0];
});

describe("main", () => {
  // Also: the keyless default engine is usable without a key.
  it("text pasted while startup is loading is translated", async () => {
    const input = document.getElementById("input") as HTMLTextAreaElement;
    input.value = "Hello world";
    input.dispatchEvent(new Event("input"));
    expect(document.documentElement.hasAttribute("data-loading")).toBe(true);
    // A clip arriving now would fill the input and be re-dispatched as typed text (then auto-copied).
    expect(api.onClipboardText).not.toHaveBeenCalled();
    releaseSettings();
    await flush();
    expect(api.onClipboardText).toHaveBeenCalledTimes(1);
    // The saved theme is applied before the card is shown.
    expect(document.documentElement.hasAttribute("data-loading")).toBe(false);
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    expect(document.documentElement.style.getPropertyValue("--font-size")).toBe("16px");
    // One read at startup serves both the theme and the rest.
    expect(startupSettingsReads).toBe(1);
    expect(api.translate).toHaveBeenCalledWith(expect.any(Number), "google-free", "Hello world", { kind: "lang", lang: "en" }, "zh-Hans");
  });

  it("left and middle clicks on output links open them externally", () => {
    const output = document.getElementById("output")!;
    const a = Object.assign(document.createElement("a"), { href: "https://example.com/", textContent: "x" });
    a.setAttribute("data-external", "");
    output.append(a);
    for (const type of ["click", "auxclick"]) {
      vi.mocked(api.openExternal).mockClear();
      const ev = new MouseEvent(type, { button: type === "click" ? 0 : 1, bubbles: true, cancelable: true });
      a.dispatchEvent(ev);
      expect(ev.defaultPrevented, type).toBe(true);
      expect(api.openExternal, type).toHaveBeenCalledWith("https://example.com/");
    }
  });

  it("badge_shows_direction: a detected en → zh-Hans translation reads EN → 中文", () => {
    const badge = byId("status");
    expect(badge.textContent).toBe("EN → 中文");
    expect(badge.hidden).toBe(false);
    expect(badge.title).toBe("Detected: English → Chinese (Simplified)");
    expect(badge.getAttribute("aria-label")).toBe("Detected: English → Chinese (Simplified)");
  });

  it("an undetermined source shows ? → EN", async () => {
    vi.mocked(api.detect).mockResolvedValueOnce({ top: null, ranked: [] });
    vi.mocked(api.resolve).mockResolvedValueOnce("en-US");
    await typeAndTranslate("12345");
    expect(byId("status").textContent).toBe("? → EN");
    expect(byId("status").title).toBe("Language not recognized → English (US)");
  });

  it("a manual source is marked manual in the badge", async () => {
    vi.mocked(api.detect).mockResolvedValueOnce({ top: "en", ranked: ["en", "zh"] });
    await typeAndTranslate("Hello there");
    expect(byId("status").textContent).toBe("EN → 中文");
    expect(byId("status-hint").hidden).toBe(false);
    vi.mocked(api.resolve).mockResolvedValueOnce("en-US");
    key("d");
    await flush();
    expect(byId("status").textContent).toBe("中文 → EN · manual");
    expect(byId("status").title).toBe("Chinese (manual) → English (US)");
  });

  it("the badge is hidden while there is no text", async () => {
    const input = byId<HTMLTextAreaElement>("input");
    input.value = "";
    input.dispatchEvent(new Event("input"));
    await flush();
    expect(byId("status").hidden).toBe(true);
  });

  it("the footer Rendered/Markdown toggle reflects the view in aria-pressed", () => {
    const rendered = byId<HTMLButtonElement>("view-rendered");
    const markdown = byId<HTMLButtonElement>("view-markdown");
    expect(rendered.closest("footer")).not.toBeNull();
    expect(markdown.closest("footer")).not.toBeNull();
    expect(rendered.getAttribute("aria-pressed")).toBe("true");
    expect(markdown.getAttribute("aria-pressed")).toBe("false");
    markdown.click();
    expect(rendered.getAttribute("aria-pressed")).toBe("false");
    expect(markdown.getAttribute("aria-pressed")).toBe("true");
    key("m");
    expect(rendered.getAttribute("aria-pressed")).toBe("true");
    expect(markdown.getAttribute("aria-pressed")).toBe("false");
  });

  it("the input placeholder mentions Ctrl+Enter saving", () => {
    expect(byId<HTMLTextAreaElement>("input").placeholder).toBe("Type or paste text (Ctrl+Enter translates and saves)");
  });

  it("the translating cue is outside the hint and not hidden at narrow widths", async () => {
    await typeAndTranslate("Busy for a while");
    // No update arrives from the mocked backend, so the translation is still running.
    const cue = byId("busy");
    expect(cue.hidden).toBe(false);
    expect(cue.textContent).toBe("translating…");
    expect(cue.closest(".hint")).toBeNull();
    expect(byId("status-hint").textContent).not.toContain("translating");
    const hidden = narrowHidden();
    expect(hidden.some((sel) => byId("status-hint").matches(sel)), "the hint is hidden when narrow").toBe(true);
    for (const sel of hidden) expect(cue.matches(sel), sel).toBe(false);
    emitUpdate(vi.mocked(api.translate).mock.lastCall![0], { kind: "done" });
    expect(cue.hidden).toBe(true);
  });

  it("an Unavailable error shows in #error, inside .lines, and is visible", async () => {
    await typeAndTranslate("Blocked text");
    const seq = vi.mocked(api.translate).mock.lastCall![0];
    emitUpdate(seq, { kind: "error", message: UNAVAILABLE });
    const err = byId("error");
    expect(err.textContent).toBe(UNAVAILABLE);
    expect(err.getAttribute("role")).toBe("alert");
    expect(err.closest(".lines")).not.toBeNull();
    const style = Object.assign(document.createElement("style"), { textContent: css });
    document.head.append(style);
    try {
      for (let n: HTMLElement | null = err; n && n !== document.body; n = n.parentElement) {
        expect(n.hidden, n.id || n.className).toBe(false);
        expect(getComputedStyle(n).display, n.id || n.className).not.toBe("none");
        expect(getComputedStyle(n).visibility, n.id || n.className).not.toBe("hidden");
      }
    } finally {
      style.remove();
    }
  });

  it("the splitter keeps the input share between 20% and 70% and persists it", () => {
    const splitter = byId("splitter");
    const stack = byId("stack");
    // Restored from localStorage ("90") and clamped.
    expect(splitter.getAttribute("aria-valuenow")).toBe("70");
    expect(stack.style.getPropertyValue("--split")).toBe("70%");
    stack.getBoundingClientRect = () => ({ top: 100, height: 1000, bottom: 1100, left: 0, right: 0, width: 0, x: 0, y: 100, toJSON() {} }) as DOMRect;
    const drag = (clientY: number) => {
      splitter.dispatchEvent(new MouseEvent("pointerdown", { clientY: 600, button: 0, bubbles: true }));
      splitter.dispatchEvent(new MouseEvent("pointermove", { clientY, bubbles: true }));
      splitter.dispatchEvent(new MouseEvent("pointerup", { clientY, bubbles: true }));
    };
    drag(150); // 5% → clamped to 20%
    expect(splitter.getAttribute("aria-valuenow")).toBe("20");
    expect(stack.style.getPropertyValue("--split")).toBe("20%");
    expect(localStorage.getItem("translator.split.stacked")).toBe("20");
    drag(1050); // 95% → clamped to 70%
    expect(splitter.getAttribute("aria-valuenow")).toBe("70");
    expect(localStorage.getItem("translator.split.stacked")).toBe("70");
    drag(500); // 40%
    expect(splitter.getAttribute("aria-valuenow")).toBe("40");
    expect(localStorage.getItem("translator.split.stacked")).toBe("40");
    // A move without a press doesn't resize.
    splitter.dispatchEvent(new MouseEvent("pointermove", { clientY: 900, bubbles: true }));
    expect(splitter.getAttribute("aria-valuenow")).toBe("40");
    // Keyboard: arrows move by 5%, still clamped.
    splitter.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(splitter.getAttribute("aria-valuenow")).toBe("45");
    expect(localStorage.getItem("translator.split.stacked")).toBe("45");
  });

  it("split_storage_per_layout_and_migrates_old_key", () => {
    // beforeAll stored the old key "90" before startup: moved to .stacked (then clamped on use), old key gone.
    expect(localStorage.getItem("translator.split")).toBeNull();
    expect(localStorage.getItem("translator.split.side")).toBeNull();
  });

  describe("layout", () => {
    const root = document.documentElement;
    const splitter = () => byId("splitter");
    const stack = () => byId("stack");
    const rect = () => (stack().getBoundingClientRect = () => ({ top: 0, height: 500, left: 100, width: 1000, right: 1100, bottom: 500, x: 100, y: 0, toJSON() {} }) as DOMRect);
    const dragX = (clientX: number) => {
      splitter().dispatchEvent(new MouseEvent("pointerdown", { clientX: 500, button: 0, bubbles: true }));
      splitter().dispatchEvent(new MouseEvent("pointermove", { clientX, bubbles: true }));
      splitter().dispatchEvent(new MouseEvent("pointerup", { clientX, bubbles: true }));
    };

    it("layout_toggle_switches_and_persists", async () => {
      const btn = byId<HTMLButtonElement>("layout");
      expect(btn.getAttribute("aria-label")).toBe("Switch layout");
      expect(root.getAttribute("data-layout")).toBe("stacked");
      vi.mocked(api.saveSettings).mockClear();
      btn.click();
      // Switched at once, before the save finishes.
      expect(root.getAttribute("data-layout")).toBe("side");
      await flush();
      const { keys_set: _k, shortcut_error: _e, ...saved } = settingsDto;
      expect(api.saveSettings).toHaveBeenCalledWith({ ...saved, layout: "side" });
      expect(splitter().getAttribute("aria-orientation")).toBe("vertical");
    });

    it("splitter_vertical_in_side_layout_clamps_20_70", () => {
      expect(root.getAttribute("data-layout")).toBe("side");
      rect();
      // Nothing stored for this layout yet: its own default, not the stacked 45.
      expect(splitter().getAttribute("aria-valuenow")).toBe("50");
      dragX(110); // 1% → 20%
      expect(splitter().getAttribute("aria-valuenow")).toBe("20");
      dragX(1090); // 99% → 70%
      expect(splitter().getAttribute("aria-valuenow")).toBe("70");
      dragX(500); // 40%
      expect(stack().style.getPropertyValue("--split")).toBe("40%");
      expect(localStorage.getItem("translator.split.side")).toBe("40");
      expect(localStorage.getItem("translator.split.stacked")).toBe("45");
      const arrow = (k: string) => splitter().dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
      arrow("ArrowRight");
      expect(splitter().getAttribute("aria-valuenow")).toBe("45");
      arrow("ArrowLeft");
      arrow("ArrowLeft");
      expect(splitter().getAttribute("aria-valuenow")).toBe("35");
      arrow("ArrowDown"); // the horizontal keys do nothing here
      expect(splitter().getAttribute("aria-valuenow")).toBe("35");
    });

    it("narrow_width_side_falls_back", async () => {
      expect(css).toMatch(/@media \(max-width: 760px\)\s*\{\s*html\[data-layout="side"\] \.stack/);
      setNarrow(true);
      // The setting is still side, but the splitter is the horizontal one on the stacked share.
      expect(root.getAttribute("data-layout")).toBe("side");
      expect(splitter().getAttribute("aria-orientation")).toBe("horizontal");
      expect(splitter().getAttribute("aria-valuenow")).toBe("45");
      splitter().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
      expect(splitter().getAttribute("aria-valuenow")).toBe("50");
      expect(localStorage.getItem("translator.split.stacked")).toBe("50");
      expect(localStorage.getItem("translator.split.side")).toBe("35");
      setNarrow(false);
      expect(splitter().getAttribute("aria-orientation")).toBe("vertical");
      expect(splitter().getAttribute("aria-valuenow")).toBe("35");
    });
  });
  it("the footer has no shortcut line", () => {
    expect(document.querySelector(".shortcuts")).toBeNull();
  });

  it("the badge hint no longer mentions Ctrl+D", async () => {
    vi.mocked(api.detect).mockResolvedValueOnce({ top: "en", ranked: ["en", "zh"] });
    await typeAndTranslate("Hello again");
    expect(byId("status-hint").textContent).toContain("auto-detected");
    expect(byId("status-hint").textContent).not.toContain("Ctrl+D");
  });

  it("ctrl_l_clears_the_input_and_focuses_it", async () => {
    await typeAndTranslate("Something to clear");
    const input = byId<HTMLTextAreaElement>("input");
    byId("copy").focus();
    // jsdom has no execCommand: the fallback empties the value and still fires an input event.
    expect(document.execCommand).toBeUndefined();
    const inputs = vi.fn();
    input.addEventListener("input", inputs);
    key("l");
    input.removeEventListener("input", inputs);
    expect(input.value).toBe("");
    expect(inputs).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(input);
    expect(byId("status").hidden).toBe(true);
    expect(api.cancel).toHaveBeenCalled();
  });

  it("ctrl_l_clears_through_the_editing_commands_so_ctrl_z_restores_the_text", async () => {
    await typeAndTranslate("Undo me");
    const input = byId<HTMLTextAreaElement>("input");
    byId("copy").focus();
    const seen: unknown[] = [];
    // What WebView2 does for insertText: replace the selection (undoably) and fire a real input event.
    const exec = vi.fn((command: string, _ui?: boolean, value?: string) => {
      seen.push([command, document.activeElement === input, input.selectionStart, input.selectionEnd]);
      input.setRangeText(value ?? "", input.selectionStart, input.selectionEnd, "end");
      input.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText" }));
      return true;
    });
    const doc = document as unknown as { execCommand?: unknown };
    doc.execCommand = exec;
    try {
      vi.mocked(api.cancel).mockClear();
      key("l");
      expect(exec).toHaveBeenCalledTimes(1);
      expect(exec).toHaveBeenCalledWith("insertText", false, "");
      // The whole text was selected in the focused input first.
      expect(seen).toEqual([["insertText", true, 0, "Undo me".length]]);
      expect(input.value).toBe("");
      expect(document.activeElement).toBe(input);
      // The input event drove the blank-input clear.
      expect(byId("status").hidden).toBe(true);
      expect(api.cancel).toHaveBeenCalled();
    } finally {
      delete doc.execCommand;
    }
  });

  it("auto copy runs the Ctrl+Shift+C path on done and flashes Copied", async () => {
    vi.mocked(api.copyMarkdown).mockClear();
    await typeAndTranslate("Copy me please");
    const seq = vi.mocked(api.translate).mock.lastCall![0];
    emitUpdate(seq, { kind: "chunk", text: "**hola**" });
    emitUpdate(seq, { kind: "done" });
    await flush();
    expect(api.copyMarkdown).toHaveBeenCalledTimes(1);
    expect(api.copyMarkdown).toHaveBeenCalledWith("**hola**");
    expect(byId("copy").textContent).toBe("Copied");
  });

  it("a manual copy during streaming is not overwritten by that request's auto-copy", async () => {
    const stream = async (text: string) => {
      await typeAndTranslate(text);
      const seq = vi.mocked(api.translate).mock.lastCall![0];
      emitUpdate(seq, { kind: "chunk", text: `**${text}**` });
      // Past the streaming repaint throttle, so the chunk is on screen.
      await new Promise((r) => setTimeout(r, 150));
      return seq;
    };
    // Ctrl+C of an output selection: a copy event inside #output.
    let seq = await stream("first manual");
    vi.mocked(api.copyMarkdown).mockClear();
    byId("output").querySelector("strong")!.dispatchEvent(new Event("copy", { bubbles: true }));
    emitUpdate(seq, { kind: "done" });
    await flush();
    expect(api.copyMarkdown).not.toHaveBeenCalled();
    // The Copy button while streaming: its copy only.
    seq = await stream("second manual");
    vi.mocked(api.copyMarkdown).mockClear();
    byId("copy").click();
    await flush();
    expect(api.copyMarkdown).toHaveBeenCalledTimes(1);
    emitUpdate(seq, { kind: "done" });
    await flush();
    expect(api.copyMarkdown).toHaveBeenCalledTimes(1);
    // The next request auto-copies again.
    seq = await stream("third auto");
    vi.mocked(api.copyMarkdown).mockClear();
    emitUpdate(seq, { kind: "done" });
    await flush();
    expect(api.copyMarkdown).toHaveBeenCalledWith("**third auto**");
  });

  it("focus_event_focuses_input_unless_settings_open", async () => {
    const input = byId<HTMLTextAreaElement>("input");
    input.value = "keep this";
    input.setSelectionRange(2, 4);
    byId("copy").focus();
    windowFocus({ payload: false });
    expect(document.activeElement).not.toBe(input);
    windowFocus({ payload: true });
    expect(document.activeElement).toBe(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([2, 4]);
    // The DOM focus event is the fallback.
    byId("copy").focus();
    window.dispatchEvent(new Event("focus"));
    expect(document.activeElement).toBe(input);
    // While the settings sheet is open, focus stays where it is.
    key(",");
    await flush();
    const field = document.querySelector<HTMLElement>(".overlay input")!;
    expect(field).not.toBeNull();
    field.focus();
    window.dispatchEvent(new Event("focus"));
    windowFocus({ payload: true });
    expect(document.activeElement).toBe(field);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await flush();
  });

  it("the minimize and close buttons sit after the gear and call the window API", () => {
    const min = byId<HTMLButtonElement>("minimize");
    const close = byId<HTMLButtonElement>("close");
    expect(min.getAttribute("aria-label")).toBe("Minimize");
    expect(close.getAttribute("aria-label")).toBe("Close");
    const bar = document.querySelector("header.bar")!;
    expect([...bar.children].slice(-3).map((n) => n.id)).toEqual(["settings", "minimize", "close"]);
    for (const b of [min, close]) {
      expect(b.type).toBe("button");
      expect(b.querySelector("svg")?.getAttribute("aria-hidden")).toBe("true");
    }
    expect(win.minimize).not.toHaveBeenCalled();
    min.click();
    expect(win.minimize).toHaveBeenCalledTimes(1);
    expect(win.close).not.toHaveBeenCalled();
    close.click();
    expect(win.close).toHaveBeenCalledTimes(1);
    expect(win.minimize).toHaveBeenCalledTimes(1);
  });

  it("with Settings open the window can still be dragged, minimised and closed", async () => {
    const style = Object.assign(document.createElement("style"), { textContent: css });
    document.head.append(style);
    key(",");
    await flush();
    try {
      const overlay = document.querySelector<HTMLElement>(".overlay")!;
      expect(overlay).not.toBeNull();
      const z = (n: Element) => getComputedStyle(n).zIndex;
      for (const id of ["minimize", "close"]) {
        const b = byId(id);
        // Positioned and stacked above the scrim, with no stacking context in between to trap it.
        expect(getComputedStyle(b).position, id).not.toBe("static");
        expect(Number(z(b)), id).toBeGreaterThan(Number(z(overlay)));
        for (let n = b.parentElement; n && n !== document.body; n = n.parentElement) {
          const cs = getComputedStyle(n);
          expect(cs.zIndex === "" || cs.zIndex === "auto", `${n.className} z-index`).toBe(true);
          expect(cs.opacity === "" || cs.opacity === "1", `${n.className} opacity`).toBe(true);
          expect(!cs.transform || cs.transform === "none", `${n.className} transform`).toBe(true);
        }
      }
      // The scrim itself is a drag region (direct hits only, so the sheet's controls are not).
      expect(overlay.getAttribute("data-tauri-drag-region")).toBe("");
      expect(overlay.querySelector("[data-tauri-drag-region]")).toBeNull();
      // The sheet starts below the header, so it never sits under the raised window buttons.
      expect(css).toMatch(/\.overlay \{[^}]*padding:\s*calc\(var\(--bar-h, 12px\) \+ 12px\) 24px 24px;/);
      expect(overlay.style.getPropertyValue("--bar-h")).toMatch(/^\d+px$/);
      win.minimize.mockClear();
      win.close.mockClear();
      byId("minimize").click();
      byId("close").click();
      expect(win.minimize).toHaveBeenCalledTimes(1);
      expect(win.close).toHaveBeenCalledTimes(1);
    } finally {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      await flush();
      style.remove();
    }
    expect(document.querySelector(".overlay")).toBeNull();
  });

  it("resize handles on the card's edges and corners start a resize in their direction", () => {
    const CURSOR: Record<string, string> = {
      North: "ns-resize", South: "ns-resize", East: "ew-resize", West: "ew-resize",
      NorthWest: "nwse-resize", SouthEast: "nwse-resize", NorthEast: "nesw-resize", SouthWest: "nesw-resize",
    };
    const box = document.querySelector<HTMLElement>(".resize")!;
    expect(box.getAttribute("aria-hidden")).toBe("true");
    const handles = [...box.querySelectorAll<HTMLElement>("[data-dir]")];
    expect(handles.map((h) => h.dataset.dir).sort()).toEqual(Object.keys(CURSOR).sort());
    const style = Object.assign(document.createElement("style"), { textContent: css });
    document.head.append(style);
    try {
      for (const h of handles) {
        const dir = h.dataset.dir!;
        expect(h.hasAttribute("data-tauri-drag-region"), dir).toBe(false);
        expect(getComputedStyle(h).cursor, dir).toBe(CURSOR[dir]);
        win.startResizeDragging.mockClear();
        // Only the primary button starts a resize.
        h.dispatchEvent(new MouseEvent("pointerdown", { button: 2, bubbles: true, cancelable: true }));
        expect(win.startResizeDragging, dir).not.toHaveBeenCalled();
        const down = new MouseEvent("pointerdown", { button: 0, bubbles: true, cancelable: true });
        h.dispatchEvent(down);
        expect(win.startResizeDragging, dir).toHaveBeenCalledWith(dir);
        expect(down.defaultPrevented, dir).toBe(true);
      }
      // Thin strips: 6 px into the card, over the transparent margin.
      expect(css).toMatch(/--resize-band:\s*calc\(var\(--frame\) \+ 6px\);/);
      // Hidden when maximised.
      expect(getComputedStyle(box).display).not.toBe("none");
      document.documentElement.setAttribute("data-maximized", "");
      expect(getComputedStyle(box).display).toBe("none");
    } finally {
      document.documentElement.removeAttribute("data-maximized");
      style.remove();
    }
  });

  it("the header and its non-interactive children are the drag region; controls are not", () => {
    const bar = document.querySelector<HTMLElement>("header.bar")!;
    const drag = (n: Element) => n.getAttribute("data-tauri-drag-region");
    // Tauri's bare attribute only matches direct hits, so each plain child carries it too.
    expect(drag(bar)).toBe("");
    for (const id of ["status", "status-hint", "busy"]) expect(drag(byId(id)), id).toBe("");
    expect(drag(bar.querySelector(".spacer")!)).toBe("");
    const controls = bar.querySelectorAll("button, select, input, label, a, textarea, [tabindex]");
    expect(controls.length).toBeGreaterThanOrEqual(5);
    for (const c of controls) expect(drag(c), c.id || c.tagName).toBeNull();
    for (const c of bar.querySelectorAll("button, select")) {
      expect(c.closest("[data-tauri-drag-region]"), c.id).toBe(bar);
    }
    // The logo is an SVG, which Tauri's drag script skips: clicks must fall through to the header.
    const style = Object.assign(document.createElement("style"), { textContent: css });
    document.head.append(style);
    try {
      expect(getComputedStyle(bar.querySelector(".logo")!).pointerEvents).toBe("none");
    } finally {
      style.remove();
    }
  });

  it("double-click maximise is left to Tauri's drag region: no extra handler toggles it", () => {
    const bar = document.querySelector<HTMLElement>("header.bar")!;
    // Tauri's drag script maps a double mousedown on the region to its own toggle; a second toggle would undo it.
    bar.dispatchEvent(new MouseEvent("mousedown", { detail: 2, bubbles: true }));
    bar.dispatchEvent(new MouseEvent("dblclick", { detail: 2, bubbles: true }));
    expect(win.toggleMaximize).not.toHaveBeenCalled();
  });

  it("data-maximized on <html> follows the window's maximised state", async () => {
    const root = document.documentElement;
    expect(root.hasAttribute("data-maximized")).toBe(false);
    win.isMaximized.mockResolvedValueOnce(true);
    windowResized();
    await flush();
    expect(root.hasAttribute("data-maximized")).toBe(true);
    win.isMaximized.mockResolvedValueOnce(false);
    windowResized();
    await flush();
    expect(root.hasAttribute("data-maximized")).toBe(false);
  });

  it("quick jump is wired: both directions, Esc, Markdown view, editing; copies are unchanged", async () => {
    await typeAndTranslate("One here. Two here.");
    const seq = vi.mocked(api.translate).mock.lastCall![0];
    emitUpdate(seq, { kind: "chunk", text: "Eins *hier*. Zwei hier." });
    emitUpdate(seq, { kind: "done" });
    await flush();
    const input = byId<HTMLTextAreaElement>("input");
    const output = byId("output");
    const mirror = byId("input-mirror");
    expect(mirror.closest(".input-wrap")).toBe(input.closest(".input-wrap"));
    expect(mirror.getAttribute("aria-hidden")).toBe("true");
    const mark = () => mirror.querySelector("mark.jump")?.textContent ?? null;
    const doc = document as unknown as { caretPositionFromPoint?: unknown };
    const clickAt = (needle: string) => {
      const walker = document.createTreeWalker(output, NodeFilter.SHOW_TEXT);
      let node: Text | null = null;
      for (let n = walker.nextNode(); n && !node; n = walker.nextNode()) if ((n as Text).data.includes(needle)) node = n as Text;
      const target = node ?? output;
      doc.caretPositionFromPoint = () => (node ? { offsetNode: node, offset: node.data.indexOf(needle) } : null);
      (target instanceof Text ? target.parentElement! : target).dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    };
    try {
      clickAt("Zwei");
      expect(mark()).toBe("Two here.");
      expect(input.selectionStart).toBe("One here. ".length);
      // Esc without Ctrl clears.
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      expect(mark()).toBeNull();

      // Input → output, after the debounce.
      input.focus();
      input.setSelectionRange(1, 1);
      input.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await new Promise((r) => setTimeout(r, 150));
      expect([...output.querySelectorAll("span.jump")].map((s) => s.textContent).join("")).toBe("Eins hier.");
      // Copying while highlighted: the Markdown and freshly rendered HTML, no highlight markup.
      vi.mocked(api.copyFormatted).mockClear();
      key("c", { altKey: true });
      await flush();
      const [html, md] = vi.mocked(api.copyFormatted).mock.lastCall!;
      expect(md).toBe("Eins *hier*. Zwei hier.");
      expect(html).not.toContain("jump");
      expect(html).toContain("<em>hier</em>");

      // Markdown view: switching clears, and there is no jump there.
      clickAt("Zwei");
      expect(mark()).toBe("Two here.");
      key("m");
      expect(mark()).toBeNull();
      expect(output.querySelector("span.jump")).toBeNull();
      clickAt("Zwei");
      expect(mark()).toBeNull();
      key("m");

      // Editing clears.
      clickAt("Zwei");
      expect(mark()).toBe("Two here.");
      input.value = "One here. Two here!";
      input.dispatchEvent(new Event("input"));
      expect(mark()).toBeNull();
    } finally {
      delete doc.caretPositionFromPoint;
    }
  });

  it("index.html hides the card until the theme is applied", () => {
    expect(html).toMatch(/<html lang="en" data-loading>/);
    expect(css).toMatch(/html\[data-loading\] \.card \{ visibility: hidden;/);
  });

  describe("clipboard translation", () => {
    const input = () => byId<HTMLTextAreaElement>("input");
    const focused = (v: boolean) => vi.spyOn(document, "hasFocus").mockReturnValue(v);

    it("ignores a clipboard-text event while the window is focused", async () => {
      const spy = focused(true);
      input().value = "";
      emitClip("copied while focused");
      await flush();
      expect(input().value).toBe("");
      spy.mockRestore();
    });

    it("fills the input and translates at once while unfocused; an identical event translates once", async () => {
      const spy = focused(false);
      vi.mocked(api.translate).mockClear();
      vi.mocked(api.copyMarkdown).mockClear();
      emitClip("Copied from Notepad");
      await flush();
      expect(input().value).toBe("Copied from Notepad");
      expect(api.translate).toHaveBeenCalledTimes(1);
      expect(api.translate).toHaveBeenCalledWith(expect.any(Number), "google-free", "Copied from Notepad", expect.anything(), "zh-Hans");
      emitClip("Copied from Notepad");
      await flush();
      expect(api.translate).toHaveBeenCalledTimes(1);
      // Its result is never auto-copied (auto_copy is on in this fixture).
      const seq = vi.mocked(api.translate).mock.lastCall![0];
      emitUpdate(seq, { kind: "chunk", text: "hola" });
      emitUpdate(seq, { kind: "done" });
      await flush();
      expect(api.copyMarkdown).not.toHaveBeenCalled();
      spy.mockRestore();
    });

    it("clicking the marker asks for the negated value", async () => {
      const btn = byId<HTMLButtonElement>("clip-watch");
      expect(btn.textContent).toBe("Clipboard off");
      expect(btn.getAttribute("aria-pressed")).toBe("false");
      btn.click();
      expect(api.setClipboardWatch).toHaveBeenLastCalledWith(true);
      emitWatch({ on: true });
      expect(btn.getAttribute("aria-pressed")).toBe("true");
      expect(btn.textContent).toBe("● Clipboard on");
      expect(byId("toast").textContent).toBe("Clipboard translation: on");
      expect(byId("toast").hidden).toBe(false);
      expect(btn.title).toBe("Translate copied text: on (Ctrl+Alt+T)");
      btn.click();
      expect(api.setClipboardWatch).toHaveBeenLastCalledWith(false);
    });

    it("a clipboard-watch event updates aria-pressed and the title", async () => {
      const btn = byId<HTMLButtonElement>("clip-watch");
      emitWatch({ on: false });
      expect(btn.getAttribute("aria-pressed")).toBe("false");
      expect(btn.title).toBe("Translate copied text: off (Ctrl+Alt+T)");
      emitWatch({ on: true });
      expect(btn.getAttribute("aria-pressed")).toBe("true");
    });
    it("after a Settings save the marker follows the saved clipboard_watch", async () => {
      const btn = byId<HTMLButtonElement>("clip-watch");
      emitWatch({ on: false });
      key(",");
      await flush();
      const saved = { ...settingsDto, clipboard_watch: true, clipboard_shortcut: "Ctrl+Shift+Y" } as unknown as api.SettingsDto;
      vi.mocked(api.getSettings).mockResolvedValue(saved);
      [...document.querySelectorAll("button")].find((b) => b.textContent === "Save")!.click();
      await flush();
      vi.mocked(api.getSettings).mockResolvedValue(settingsDto as unknown as api.SettingsDto);
      expect(btn.getAttribute("aria-pressed")).toBe("true");
      expect(btn.title).toBe("Translate copied text: on (Ctrl+Shift+Y)");
      expect(document.querySelector(".overlay")).toBeNull();
    });
    it("ignores blank clipboard text", async () => {
      const spy = focused(false);
      input().value = "keep";
      emitClip("   \n");
      await flush();
      expect(input().value).toBe("keep");
      spy.mockRestore();
    });

    it("an accepted clip clears the quick-jump highlight", async () => {
      await typeAndTranslate("One here. Two here.");
      const seq = vi.mocked(api.translate).mock.lastCall![0];
      emitUpdate(seq, { kind: "chunk", text: "Eins hier. Zwei hier." });
      emitUpdate(seq, { kind: "done" });
      await flush();
      // Input to output jump, after the debounce.
      input().focus();
      input().setSelectionRange(1, 1);
      input().dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await new Promise((r) => setTimeout(r, 150));
      const output = byId("output");
      expect(output.querySelector("span.jump")).not.toBeNull();
      const spy = focused(false);
      emitClip("Fresh clip text");
      await flush();
      expect(input().value).toBe("Fresh clip text");
      expect(output.querySelector("span.jump")).toBeNull();
      expect(byId("input-mirror").querySelector("mark.jump")).toBeNull();
      spy.mockRestore();
    });

    it("shows a failed toggle on the marker's title, then restores it", async () => {
      vi.useFakeTimers();
      try {
        const btn = byId<HTMLButtonElement>("clip-watch");
        const before = btn.title;
        vi.mocked(api.setClipboardWatch).mockRejectedValueOnce("boom");
        btn.click();
        await vi.advanceTimersByTimeAsync(0);
        expect(btn.title).toBe("Couldn't toggle clipboard translation: boom");
        await vi.advanceTimersByTimeAsync(4000);
        expect(btn.title).toBe(before);
      } finally {
        vi.useRealTimers();
      }
    });
  });
  it("Ctrl+Enter saves the finished translation to history and shows a toast", async () => {
    vi.mocked(api.saveHistory).mockClear();
    await typeAndTranslate("Save me please");
    const seq = vi.mocked(api.translate).mock.calls.at(-1)![0];
    expect(api.saveHistory).not.toHaveBeenCalled();
    emitUpdate(seq, { kind: "chunk", text: "请保存我" });
    emitUpdate(seq, { kind: "done" });
    await flush();
    expect(api.saveHistory).toHaveBeenCalledTimes(1);
    expect(api.saveHistory).toHaveBeenCalledWith({
      source_text: "Save me please", output: "请保存我", source: "en", target: "zh-Hans", engine: "google-free", from_picture: false,
    });
    const toast = byId("toast");
    expect(toast.hidden).toBe(false);
    expect(toast.textContent).toBe("Saved to history");
  });
});

describe("history page", () => {
  it("Ctrl+H opens it, rests main shortcuts, and choosing an entry restores it without translating", async () => {
    vi.mocked(api.listHistory).mockResolvedValueOnce([
      { id: "h1", created_at: Date.now(), source_text: "From history", output: "来自历史", source: "en", target: "zh-Hans", engine: "google-free", starred: false, from_picture: false },
    ]);
    const input = byId<HTMLTextAreaElement>("input");
    input.value = "keep me";
    vi.mocked(api.translate).mockClear();
    key("h");
    await flush();
    expect(document.querySelector(".history-panel")).not.toBeNull();
    key("l");
    expect(input.value).toBe("keep me");
    document.querySelector<HTMLElement>('[role="option"]')!.click();
    await flush();
    expect(document.querySelector(".history-panel")).toBeNull();
    expect(input.value).toBe("From history");
    expect(byId("output").textContent).toContain("来自历史");
    expect(api.translate).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(input);
  });

  it("the header History button opens it", async () => {
    byId("history").click();
    await flush();
    expect(document.querySelector(".history-panel")).not.toBeNull();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await flush();
    expect(document.querySelector(".history-panel")).toBeNull();
  });

  it("only one page is open: the other header button does nothing while one is open", async () => {
    const esc = () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    byId("history").click();
    await flush();
    byId("settings").click();
    await flush();
    expect(document.querySelectorAll(".overlay")).toHaveLength(1);
    expect(document.querySelector(".history-panel")).not.toBeNull();
    esc();
    await flush();
    byId("settings").click();
    await flush();
    expect(document.querySelector(".settings-panel")).not.toBeNull();
    byId("history").click();
    await flush();
    expect(document.querySelectorAll(".overlay")).toHaveLength(1);
    esc();
    await flush();
    expect(document.querySelectorAll(".overlay")).toHaveLength(0);
  });
});

describe("help page", () => {
  const esc = () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  const f1 = (init: KeyboardEventInit = {}) =>
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F1", bubbles: true, cancelable: true, ...init }));

  afterEach(async () => {
    esc();
    await flush();
  });

  it("F1 opens Help, and Esc closes it and focuses the input", async () => {
    const ev = new KeyboardEvent("keydown", { key: "F1", bubbles: true, cancelable: true });
    window.dispatchEvent(ev);
    await flush();
    expect(ev.defaultPrevented).toBe(true);
    expect(document.querySelector(".help-panel")).not.toBeNull();
    esc();
    await flush();
    expect(document.querySelector(".help-panel")).toBeNull();
    expect(document.activeElement).toBe(byId("input"));
  });

  it("F1 moves focus out of the input into the page", async () => {
    byId("input").focus();
    expect(document.activeElement).toBe(byId("input"));
    f1();
    await flush();
    expect(document.activeElement).not.toBe(byId("input"));
    expect(document.activeElement).toBe(document.querySelector(".help-panel"));
  });

  it("F1 with a modifier does nothing", async () => {
    f1({ ctrlKey: true });
    f1({ shiftKey: true });
    await flush();
    expect(document.querySelector(".help-panel")).toBeNull();
  });

  it("the header Help button opens it, shows the clipboard shortcut, and is between History and Settings", async () => {
    expect(byId("history").nextElementSibling).toBe(byId("help"));
    expect(byId("help").nextElementSibling).toBe(byId("settings"));
    byId("help").click();
    await flush();
    expect(document.querySelector(".help-panel")).not.toBeNull();
    const shortcut = /\((.+)\)$/.exec(byId("clip-watch").title)![1];
    expect([...document.querySelectorAll(".help-panel tr")].pop()!.children[0].textContent).toBe(shortcut);
  });

  it("F1 and the Help button do nothing while another page is open, and vice versa", async () => {
    byId("history").click();
    await flush();
    f1();
    byId("help").click();
    await flush();
    expect(document.querySelectorAll(".overlay")).toHaveLength(1);
    expect(document.querySelector(".help-panel")).toBeNull();
    esc();
    await flush();
    byId("help").click();
    await flush();
    byId("settings").click();
    key("h");
    await flush();
    expect(document.querySelectorAll(".overlay")).toHaveLength(1);
    expect(document.querySelector(".help-panel")).not.toBeNull();
  });
});
