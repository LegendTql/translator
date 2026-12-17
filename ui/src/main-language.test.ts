// @vitest-environment jsdom
// The interface language in main.ts: at startup, and switched from Settings without a reload.
/// <reference types="vite/client" />
import html from "../index.html?raw";
import { beforeAll, describe, expect, it, vi } from "vitest";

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
  clipboard_remote: false,
  picture_reader: "windows",
  picture_ai_engine: null,
  // "Follow Windows" on a Chinese Windows.
  ui_language: "system",
  ui_language_resolved: "zh-Hans",
  shortcut_error: null,
  keys_set: {},
};

vi.mock("./api", () => ({
  onTranslation: vi.fn(async () => () => {}),
  getSettings: vi.fn(async () => settingsDto),
  saveSettings: vi.fn(async () => undefined),
  setApiKey: vi.fn(async () => undefined),
  listLanguages: vi.fn(async () => ({
    sources: [{ code: "en", name: "English" }, { code: "zh", name: "Chinese" }],
    targets: [{ tag: "zh-Hans", name: "Chinese (Simplified)", base: "zh" }, { tag: "en-US", name: "English (US)", base: "en" }],
  })),
  listEngines: vi.fn(async () => [
    { id: "google-free", name: "Google 翻译（免费）", hasKey: false, needsKey: false },
    { id: "claude", name: "Claude", hasKey: false, needsKey: true },
  ]),
  listFonts: vi.fn(async () => []),
  detect: vi.fn(async () => ({ top: "en", ranked: ["en"] })),
  resolve: vi.fn(async () => "zh-Hans"),
  translate: vi.fn(async () => undefined),
  cancel: vi.fn(async () => undefined),
  setLastEngine: vi.fn(async () => undefined),
  setClipboardWatch: vi.fn(async () => undefined),
  onClipboardText: vi.fn(async () => () => {}),
  onClipboardWatch: vi.fn(async () => () => {}),
  listHistory: vi.fn(async () => []),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    minimize: vi.fn(async () => undefined),
    close: vi.fn(async () => undefined),
    isMaximized: vi.fn(async () => false),
    startResizeDragging: vi.fn(async () => undefined),
    onFocusChanged: vi.fn(async () => () => {}),
    onResized: vi.fn(async () => () => {}),
  }),
}));

const flush = async () => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};
const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

beforeAll(async () => {
  window.matchMedia = ((q: string) => ({ media: q, matches: false, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
  document.body.innerHTML = html.slice(html.indexOf("<body>") + 6, html.indexOf("<script"));
  document.documentElement.setAttribute("data-loading", "");
  await import("./main");
  await flush();
});

describe("interface language", () => {
  it("follow windows uses resolved language: the page starts in Chinese", () => {
    expect(document.documentElement.lang).toBe("zh-Hans");
    expect(byId("history").title).toBe("历史记录（Ctrl+H）");
    expect(byId("history").getAttribute("aria-label")).toBe("历史记录");
    expect(byId("input").getAttribute("placeholder")).toBe("输入或粘贴文本（Ctrl+Enter 立即翻译并保存）");
    expect(byId("copy").textContent).toBe("复制");
    expect(byId("busy").textContent).toBe("翻译中…");
  });
});
