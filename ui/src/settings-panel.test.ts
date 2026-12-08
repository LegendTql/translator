// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const dto = {
  version: 1,
  rules: [{ source: "en", target: "zh-Hans" }],
  fallback_target: "en-US",
  fallback_target_alt: "zh-Hans",
  default_engine: "claude",
  last_engine: null,
  debounce_ms: 700,
  claude_model: "claude-haiku-5-5",
  deepseek_model: "deepseek-chat",
  openai_profiles: [],
  keys_set: { claude: false, google: false, deepseek: false, deepl: false },
};

vi.mock("./api", () => ({
  getSettings: vi.fn(async () => dto),
  listLanguages: vi.fn(async () => ({
    sources: [{ code: "en", name: "English" }, { code: "zh", name: "Chinese" }],
    targets: [
      { tag: "en-US", name: "English (US)", base: "en" },
      { tag: "zh-Hans", name: "Chinese (Simplified)", base: "zh" },
    ],
  })),
  listEngines: vi.fn(async () => [
    { id: "claude", name: "Claude", hasKey: false, needsKey: true },
    { id: "google", name: "Google", hasKey: false, needsKey: true },
    { id: "deepl", name: "DeepL", hasKey: false, needsKey: true },
  ]),
  saveSettings: vi.fn(async () => undefined),
  setApiKey: vi.fn(async () => undefined),
}));

import * as api from "./api";
import { openSettings } from "./settings-view";

const tick = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  document.body.replaceChildren();
  vi.clearAllMocks();
});

describe("settings panel", () => {
  it("renders the overlay with rules, default engine and key fields", async () => {
    const onSaved = vi.fn();
    const closed = openSettings({ onSaved });
    await tick();
    const overlay = document.body.querySelector(".overlay");
    expect(overlay).not.toBeNull();
    expect(overlay!.querySelectorAll(".rules .row")).toHaveLength(1);
    expect(overlay!.querySelectorAll('input[type="password"]')).toHaveLength(4);
    const labels = [...overlay!.querySelectorAll("label.field")].map((l) => l.textContent);
    expect(labels.some((t) => t?.startsWith("Default engine"))).toBe(true);
    expect(labels.some((t) => t?.startsWith("DeepSeek API key"))).toBe(true);
    expect(labels.some((t) => t?.startsWith("Google Cloud API key"))).toBe(true);
    expect(labels.some((t) => t?.startsWith("DeepSeek model"))).toBe(true);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await closed;
  });

  it("renders as a sheet with grouped sections and Cancel/Save at the bottom", async () => {
    const closed = openSettings();
    await tick();
    const sheet = document.body.querySelector(".overlay > .settings-panel.sheet")!;
    expect(sheet).not.toBeNull();
    const titles = [...sheet.querySelectorAll("section > h3")].map((h) => h.textContent);
    expect(titles).toEqual(["Pair rules", "Fallbacks", "Engines", "Behavior"]);
    for (const section of sheet.querySelectorAll("section")) expect(section.querySelector(":scope > .group"), section.textContent!).not.toBeNull();
    expect([...sheet.querySelectorAll(":scope > .actions button")].map((b) => b.textContent)).toEqual(["Cancel", "Save"]);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await closed;
  });

  it("Esc closes the overlay and resolves", async () => {
    const closed = openSettings();
    await tick();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await closed;
    expect(document.body.querySelector(".overlay")).toBeNull();
    expect(api.saveSettings).not.toHaveBeenCalled();
  });

  it("Save with unchanged key fields saves settings only", async () => {
    const onSaved = vi.fn();
    const closed = openSettings({ onSaved });
    await tick();
    const save = [...document.body.querySelectorAll("button")].find((b) => b.textContent === "Save")!;
    save.click();
    await closed;
    expect(api.saveSettings).toHaveBeenCalledTimes(1);
    expect(api.setApiKey).not.toHaveBeenCalled();
    expect(onSaved).toHaveBeenCalledTimes(1);
  });
});
