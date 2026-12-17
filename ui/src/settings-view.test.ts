import { describe, expect, it } from "vitest";
import { addRule, clampDebounce, defaultEngineChoices, keyFieldPlaceholder, rowsToSettings, type SettingsRows } from "./settings-view";
import type { Settings } from "./api";

const base: Settings = {
  version: 1,
  rules: [{ source: "en", target: "zh-Hans" }],
  fallback_target: "en-US",
  fallback_target_alt: "zh-Hans",
  default_engine: "claude",
  last_engine: "google",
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
  ui_language: "en",
};

describe("addRule", () => {
  it("adds the first source without a rule, targeting the fallback", () => {
    expect(addRule([{ source: "en", target: "zh-Hans" }], ["en", "zh"], "en-US")).toEqual([
      { source: "en", target: "zh-Hans" },
      { source: "zh", target: "en-US" },
    ]);
    expect(addRule([], ["en", "zh"], "en-US")[0]).toEqual({ source: "en", target: "en-US" });
  });
  it("returns the rules unchanged when every source has one", () => {
    const rules = [{ source: "en", target: "zh-Hans" }, { source: "zh", target: "en-US" }];
    expect(addRule(rules, ["en", "zh"], "en-US")).toEqual(rules);
  });
  it("does not mutate its input", () => {
    const rules: { source: string; target: string }[] = [];
    addRule(rules, ["en"], "zh-Hans");
    expect(rules).toEqual([]);
  });
});

describe("rowsToSettings", () => {
  const rows: SettingsRows = {
    rules: [{ source: "zh", target: "en-GB" }],
    fallback_target: "zh-Hant",
    fallback_target_alt: "en-US",
    default_engine: "deepl",
    debounce_ms: 900,
    claude_model: " claude-x ",
    deepseek_model: " deepseek-reasoner ",
    openai_profiles: [{ id: "p1", name: " Local ", base_url: " http://x/v1 ", model: " m " }],
    proxy_url: " http://127.0.0.1:7890 ",
    auto_copy: false,
    theme_mode: "dark",
    accent: "#6e56cf",
    ui_font: " Segoe UI ",
    code_font: "",
    font_size: 18,
    layout: "side",
    clipboard_watch: true,
    clipboard_shortcut: "Ctrl+Alt+V",
    clipboard_remote: true,
    picture_reader: "ai",
    picture_ai_engine: "openai:p1",
    ui_language: "zh-Hans",
  };
  it("overlays the edited fields and keeps the rest of the base", () => {
    const s = rowsToSettings(base, rows);
    expect(s.version).toBe(1);
    expect(s.last_engine).toBe("google");
    expect(s.rules).toEqual([{ source: "zh", target: "en-GB" }]);
    expect(s.fallback_target).toBe("zh-Hant");
    expect(s.default_engine).toBe("deepl");
    expect(s.debounce_ms).toBe(900);
    expect(s.auto_copy).toBe(false);
    expect(s.theme_mode).toBe("dark");
    expect(s.accent).toBe("#6e56cf");
    expect(s.font_size).toBe(18);
    expect(s.clipboard_watch).toBe(true);
    expect(s.clipboard_shortcut).toBe("Ctrl+Alt+V");
    expect(s.clipboard_remote).toBe(true);
    expect(s.picture_reader).toBe("ai");
    expect(s.picture_ai_engine).toBe("openai:p1");
    expect(s.ui_language).toBe("zh-Hans");
  });
  it("never sends the resolved interface language back", () => {
    const dto = { ...base, ui_language: "system" as const, ui_language_resolved: "zh-Hans" as const, keys_set: {}, shortcut_error: null };
    const s = rowsToSettings(dto, { ...rows, ui_language: "system" });
    expect(s.ui_language).toBe("system");
    expect("ui_language_resolved" in s).toBe(false);
    expect("keys_set" in s).toBe(false);
  });
  it("trims the font names and clamps the text size", () => {
    expect(rowsToSettings(base, rows).ui_font).toBe("Segoe UI");
    expect(rowsToSettings(base, { ...rows, font_size: 40 }).font_size).toBe(20);
    expect(rowsToSettings(base, { ...rows, font_size: 3 }).font_size).toBe(12);
  });
  it("trims text fields", () => {
    const s = rowsToSettings(base, rows);
    expect(s.claude_model).toBe("claude-x");
    expect(s.deepseek_model).toBe("deepseek-reasoner");
    expect(s.openai_profiles[0]).toEqual({ id: "p1", name: "Local", base_url: "http://x/v1", model: "m" });
    expect(s.proxy_url).toBe("http://127.0.0.1:7890");
  });
  it("sends a blank proxy as null (use the system proxy)", () => {
    expect(rowsToSettings(base, { ...rows, proxy_url: "   " }).proxy_url).toBeNull();
    expect(rowsToSettings(base, { ...rows, proxy_url: null }).proxy_url).toBeNull();
  });
  it("does not mutate the base", () => {
    rowsToSettings(base, rows);
    expect(base.rules).toEqual([{ source: "en", target: "zh-Hans" }]);
  });
});

describe("keyFieldPlaceholder", () => {
  it("marks a stored key", () => {
    expect(keyFieldPlaceholder(true)).toBe("•••• set");
    expect(keyFieldPlaceholder(false)).toBe("");
  });
});

describe("defaultEngineChoices", () => {
  const engines = [
    { id: "claude", name: "Claude" },
    { id: "openai:old", name: "Old" },
    { id: "google", name: "Google" },
  ];
  const prof = (id: string, name: string) => ({ id, name, base_url: "u", model: "m" });
  it("lists built-ins plus every current profile, including unsaved ones", () => {
    const { options } = defaultEngineChoices(engines, [prof("new", "Mine")], "claude");
    expect(options).toEqual([["claude", "Claude"], ["google", "Google"], ["openai:new", "Mine"]]);
  });
  it("keeps a valid choice, including an unsaved profile", () => {
    expect(defaultEngineChoices(engines, [prof("new", "Mine")], "openai:new").value).toBe("openai:new");
  });
  it("resets to google-free when the chosen profile was removed", () => {
    expect(defaultEngineChoices(engines, [], "openai:old").value).toBe("google-free");
  });
});

describe("rowsToSettings extras", () => {
  const rows = { rules: [], fallback_target: "en-US", fallback_target_alt: "zh-Hans", default_engine: "claude", debounce_ms: 700, claude_model: "m", deepseek_model: "d", openai_profiles: [], proxy_url: null, auto_copy: true, theme_mode: "system" as const, accent: "#0A64D6", ui_font: "", code_font: "", font_size: 15, layout: "stacked" as const, clipboard_watch: false, clipboard_shortcut: "Ctrl+Alt+T", clipboard_remote: false, picture_reader: "windows", picture_ai_engine: null, ui_language: "en" as const };
  it("drops keys_set from the payload", () => {
    const s = rowsToSettings({ ...base, keys_set: { claude: true } }, rows);
    expect("keys_set" in s).toBe(false);
    expect("shortcut_error" in rowsToSettings({ ...base, keys_set: {}, shortcut_error: "x" }, rows)).toBe(false);
  });
  it("clamps the debounce", () => {
    expect(clampDebounce(0)).toBe(700);
    expect(clampDebounce(NaN)).toBe(700);
    expect(clampDebounce(50)).toBe(200);
    expect(clampDebounce(99999)).toBe(5000);
    expect(clampDebounce(900)).toBe(900);
  });
});
