import { describe, expect, it } from "vitest";
import { addRule, keyFieldPlaceholder, rowsToSettings, type SettingsRows } from "./settings-view";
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
  openai_profiles: [],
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
    openai_profiles: [{ id: "p1", name: " Local ", base_url: " http://x/v1 ", model: " m " }],
  };
  it("overlays the edited fields and keeps the rest of the base", () => {
    const s = rowsToSettings(base, rows);
    expect(s.version).toBe(1);
    expect(s.last_engine).toBe("google");
    expect(s.rules).toEqual([{ source: "zh", target: "en-GB" }]);
    expect(s.fallback_target).toBe("zh-Hant");
    expect(s.default_engine).toBe("deepl");
    expect(s.debounce_ms).toBe(900);
  });
  it("trims text fields", () => {
    const s = rowsToSettings(base, rows);
    expect(s.claude_model).toBe("claude-x");
    expect(s.openai_profiles[0]).toEqual({ id: "p1", name: "Local", base_url: "http://x/v1", model: "m" });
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
