// @vitest-environment jsdom
// Startup and link handling in main.ts, against index.html with the Tauri API mocked.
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
  keys_set: { claude: true },
};

vi.mock("./api", () => ({
  onTranslation: vi.fn(async () => () => {}),
  getSettings: vi.fn(async () => settingsDto),
  listLanguages: vi.fn(async () => ({ sources: [{ code: "en", name: "English" }], targets: [{ tag: "zh-Hans", name: "Chinese (Simplified)", base: "zh" }] })),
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
}));

import * as api from "./api";

const flush = async () => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

let releaseSettings: () => void = () => {};

beforeAll(async () => {
  document.body.innerHTML = html.slice(html.indexOf("<body>") + 6, html.indexOf("<script"));
  // Hold startup inside its IPC round trips until the test has typed.
  vi.mocked(api.getSettings).mockImplementationOnce(
    () => new Promise((r) => (releaseSettings = () => r(settingsDto as unknown as api.SettingsDto))),
  );
  await import("./main");
});

describe("main", () => {
  // Also: the keyless default engine is usable without a key.
  it("text pasted while startup is loading is translated", async () => {
    const input = document.getElementById("input") as HTMLTextAreaElement;
    input.value = "Hello world";
    input.dispatchEvent(new Event("input"));
    releaseSettings();
    await flush();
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
});
