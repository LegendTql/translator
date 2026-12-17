// @vitest-environment jsdom
// The interface language in main.ts: at startup, and switched from Settings without a reload.
/// <reference types="vite/client" />
import html from "../index.html?raw";
import { beforeAll, describe, expect, it, vi } from "vitest";
import * as api from "./api";
import { openPicture } from "./picture-view";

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

// What the backend has saved; a save resolves the language as the backend would on a Chinese Windows.
const saved = vi.hoisted(() => ({ current: {} as Record<string, unknown> }));

vi.mock("./api", () => ({
  onTranslation: vi.fn(async () => () => {}),
  getSettings: vi.fn(async () => ({ ...saved.current })),
  saveSettings: vi.fn(async (s: Record<string, unknown>) => {
    saved.current = { ...saved.current, ...s, ui_language_resolved: s.ui_language === "en" ? "en" : "zh-Hans" };
  }),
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
  saveHistory: vi.fn(async () => ({})),
  readPicture: vi.fn(),
  translateParagraphs: vi.fn(async () => []),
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
const languageSelect = () =>
  [...document.querySelectorAll<HTMLSelectElement>(".settings-panel select")].find((s) => [...s.options].some((o) => o.value === "zh-Hans" && o.textContent === "简体中文"))!;
function pickLanguage(value: string): void {
  const menu = languageSelect();
  menu.value = value;
  menu.dispatchEvent(new Event("change"));
}
/** Opens Settings from the header, picks the interface language by its name and saves. */
async function saveLanguage(name: "English" | "简体中文"): Promise<void> {
  byId("settings").click();
  await flush();
  pickLanguage(name === "English" ? "en" : "zh-Hans");
  [...document.querySelectorAll<HTMLButtonElement>(".settings-panel .actions button")].at(-1)!.click();
  await flush();
  expect(document.querySelector(".settings-panel")).toBeNull();
}
async function typeAndTranslate(text: string): Promise<void> {
  const input = byId<HTMLTextAreaElement>("input");
  input.value = text;
  input.dispatchEvent(new Event("input"));
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
  await flush();
}

beforeAll(async () => {
  saved.current = { ...settingsDto };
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

  it("language menus show Chinese names in Chinese", async () => {
    expect([...byId<HTMLSelectElement>("target").options].map((o) => o.textContent)).toEqual(["目标语言", "简体中文", "英语（美国）"]);
    await typeAndTranslate("Hello world");
    expect(byId("status").title).toBe("识别为英语 → 简体中文");
    expect(byId("status-hint").textContent).toBe("自动识别");
    // The engine names come from the backend, in its language; a missing key is marked in Chinese.
    expect([...byId<HTMLSelectElement>("engine").options].map((o) => o.textContent)).toEqual(["Google 翻译（免费）", "Claude（未设置密钥）"]);
    expect(byId("clip-watch").textContent).toBe("剪贴板翻译：关");
    expect(byId("view-markdown").textContent).toBe("源码");
    expect(byId("view-markdown").title).toBe("Markdown 源码（Ctrl+M）");
    expect(byId("clip-watch").title).toBe("翻译复制的文本：已关闭（Ctrl+Alt+T）");
  });

  it("saving Chinese switches the page without reload", async () => {
    await saveLanguage("English");
    expect(document.documentElement.lang).toBe("en");
    expect(byId("history").title).toBe("History (Ctrl+H)");
    expect(byId("settings").getAttribute("aria-label")).toBe("Settings");
    expect(byId("input").getAttribute("placeholder")).toBe("Type or paste text (Ctrl+Enter translates and saves)");
    expect([...byId<HTMLSelectElement>("target").options].map((o) => o.textContent)).toEqual(["Target", "Chinese (Simplified)", "English (US)"]);
    // The status line, the marker and the engine menu are drawn again too.
    expect(byId("status").title).toBe("Detected: English → Chinese (Simplified)");
    expect(byId("status-hint").textContent).toBe("auto-detected");
    expect(byId("clip-watch").textContent).toBe("Clipboard off");
    expect(byId("engine").querySelectorAll("option")[1].textContent).toBe("Claude (no key)");
    expect(byId<HTMLSelectElement>("target").value).toBe("zh-Hans");

    await saveLanguage("简体中文");
    expect(document.documentElement.lang).toBe("zh-Hans");
    expect(byId("history").title).toBe("历史记录（Ctrl+H）");
    expect(byId("status").title).toBe("识别为英语 → 简体中文");
    expect(byId("copy").textContent).toBe("复制");
  });

  it("the interface language select offers Follow Windows, English and 简体中文, each in its own language", async () => {
    byId("settings").click();
    await flush();
    const menu = languageSelect();
    expect([...menu.options].map((o) => [o.value, o.textContent])).toEqual([["system", "跟随系统"], ["en", "English"], ["zh-Hans", "简体中文"]]);
    expect(menu.value).toBe("zh-Hans");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await flush();
    await saveLanguage("English");
    byId("settings").click();
    await flush();
    expect([...languageSelect().options].map((o) => o.textContent)).toEqual(["Follow Windows", "English", "简体中文"]);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await flush();
    await saveLanguage("简体中文");
  });

  it("open settings panel re-renders in the new language after save", async () => {
    // A key that can't be stored keeps the sheet open after the save, with the failure shown.
    vi.mocked(api.setApiKey).mockRejectedValueOnce("credential store unavailable");
    byId("settings").click();
    await flush();
    const key = [...document.querySelectorAll<HTMLInputElement>('.settings-panel input[type="password"]')][0];
    key.value = "sk-test";
    pickLanguage("en");
    [...document.querySelectorAll<HTMLButtonElement>(".settings-panel .actions button")].at(-1)!.click();
    await flush();
    const sheet = document.querySelector(".settings-panel")!;
    expect(document.querySelectorAll(".settings-panel")).toHaveLength(1);
    expect(sheet.querySelector("h2")!.textContent).toBe("Settings");
    expect(sheet.querySelector(".error")!.textContent).toBe("Settings saved, but the Claude key could not be updated: credential store unavailable");
    expect(languageSelect().value).toBe("en");
    // The key that was not stored is back in its field, so Save can try it again; nothing else kept it.
    const again = [...document.querySelectorAll<HTMLInputElement>('.settings-panel input[type="password"]')];
    expect(again.map((k) => k.value)).toEqual(["sk-test", "", "", ""]);
    expect(JSON.stringify(vi.mocked(api.saveSettings).mock.calls)).not.toContain("sk-test");
    expect(JSON.stringify({ ...localStorage })).not.toContain("sk-test");
    vi.mocked(api.setApiKey).mockClear();
    [...document.querySelectorAll<HTMLButtonElement>(".settings-panel .actions button")].at(-1)!.click();
    await flush();
    expect(api.setApiKey).toHaveBeenCalledWith("claude", "sk-test");
    expect(document.querySelector(".settings-panel")).toBeNull();
    byId("settings").click();
    await flush();
    // Once stored (or the sheet closed), the typed key is gone from memory.
    expect([...document.querySelectorAll<HTMLInputElement>('.settings-panel input[type="password"]')][0].value).toBe("");
    expect(byId("history").title).toBe("History (Ctrl+H)");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await flush();
    expect(document.querySelector(".settings-panel")).toBeNull();
    await saveLanguage("简体中文");
  });

  it("an open picture follows a language switch", async () => {
    const png = new Blob([new Uint8Array([137, 80, 78, 71])], { type: "image/png" });
    globalThis.createImageBitmap = (async () => ({ width: 40, height: 30, close() {} })) as unknown as typeof createImageBitmap;
    HTMLCanvasElement.prototype.getContext = function () {
      return {
        drawImage() {}, fillRect() {}, clearRect() {}, fillText() {}, save() {}, restore() {}, translate() {}, rotate() {},
        beginPath() {}, rect() {}, clip() {}, measureText: (t: string) => ({ width: t.length * 5 }),
        getImageData: (_x: number, _y: number, w: number, h: number) => ({ data: new Uint8ClampedArray(w * h * 4).fill(255) }),
      };
    } as unknown as typeof HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.toBlob = (cb: BlobCallback, type?: string) => cb(new Blob(["x"], { type }));
    let finish: (r: { paragraphs: never[]; angle: number; chinese_missing: boolean }) => void = () => {};
    const read = new Promise<{ paragraphs: never[]; angle: number; chinese_missing: boolean }>((r) => (finish = r));
    vi.mocked(api.readPicture).mockReturnValueOnce(read);
    void openPicture(png, "a.png", { settings: () => ({ picture_reader: "windows", picture_ai_engine: null }), engineName: (id) => id, engine: "google-free", target: null, targetManual: false, saveHistory() {} });
    await flush();
    expect(byId("picture-status").textContent).toBe("正在识别…");
    await saveLanguage("English");
    expect(byId("picture-status").textContent).toBe("Reading…");
    expect(byId("picture-copy-text").textContent).toBe("Copy text");
    finish({ paragraphs: [], angle: 0, chinese_missing: false });
    await flush();
    expect(byId("picture-status").textContent).toBe("No text found in this picture");
    await saveLanguage("简体中文");
    expect(byId("picture-status").textContent).toBe("图片中没有找到文字");
    expect(byId("picture-copy-text").textContent).toBe("复制文字");
  });
});
