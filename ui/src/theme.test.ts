// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ACCENT_PRESETS,
  CODE_FALLBACK,
  DEFAULT_ACCENT,
  UI_FALLBACK,
  accentPalette,
  applyTheme,
  clampFontSize,
  contrast,
  cssString,
  fontStack,
  isSafeFontName,
  revealWithTheme,
  type Theme,
} from "./theme";

const theme = (t: Partial<Theme> = {}): Theme => ({ theme_mode: "system", accent: DEFAULT_ACCENT, ui_font: "", code_font: "", font_size: 15, layout: "stacked", ...t });

// The surfaces accent-coloured text and focus rings sit on (styles.css): card, output, sheet, group/controls.
const LIGHT_SURFACES = ["#ffffff", "#fafafc", "#f2f2f5", "#f4f4f7"];
const DARK_SURFACES = ["#1e1e20", "#19191b", "#232326", "#2c2c2f", "#252528"];
const SAMPLES = [...ACCENT_PRESETS.map((p) => p.hex), "#7FD3FF", "#FFFF00", "#FFFFFF", "#000000", "#101010", "#00FF00", "#808080"];

let root: HTMLElement;
beforeEach(() => {
  root = document.createElement("html");
});

describe("accentPalette", () => {
  it("accent_contrast_autodarken: a light accent is darkened for white button text", () => {
    const p = accentPalette("#7FD3FF");
    expect(contrast("#ffffff", p["--accent-strong"])).toBeGreaterThanOrEqual(4.5);
    expect(contrast("#ffffff", p["--accent-hover"])).toBeGreaterThanOrEqual(4.5);
    expect(p["--accent-hover"]).not.toBe(p["--accent-strong"]);
    // Still the same blue, only darker.
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(p["--accent-strong"].slice(i, i + 2), 16));
    expect(b).toBeGreaterThan(g);
    expect(g).toBeGreaterThan(r);
  });

  it("an accent that already passes is used as is for buttons", () => {
    expect(accentPalette("#0A64D6")["--accent-strong"]).toBe("#0a64d6");
    expect(accentPalette("#6E56CF")["--accent-strong"]).toBe("#6e56cf");
  });

  for (const hex of SAMPLES) {
    it(`${hex}: every derived pair meets its contrast target`, () => {
      const p = accentPalette(hex);
      for (const bg of ["--accent-strong", "--accent-hover"]) expect(contrast("#ffffff", p[bg]), bg).toBeGreaterThanOrEqual(4.5);
      // Links 4.5:1, focus rings 3:1 (the same colour).
      for (const s of LIGHT_SURFACES) expect(contrast(p["--accent"], s), `light link on ${s}`).toBeGreaterThanOrEqual(4.5);
      for (const s of DARK_SURFACES) expect(contrast(p["--accent-on-dark"], s), `dark link on ${s}`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(p["--accent-badge-fg"], p["--accent-badge-bg"]), "light badge").toBeGreaterThanOrEqual(4.5);
      expect(contrast(p["--accent-badge-fg-dark"], p["--accent-badge-bg-dark"]), "dark badge").toBeGreaterThanOrEqual(4.5);
      for (const v of Object.values(p)) expect(v).toMatch(/^#[0-9a-f]{6}$|^rgba\(\d+, \d+, \d+, [\d.]+\)$/);
    });
  }

  it("an invalid accent falls back to the default instead of reaching the CSS", () => {
    for (const bad of ["red", "#fff", "url(x)", "#0A64D6; color: red", ""]) expect(accentPalette(bad), bad).toEqual(accentPalette(DEFAULT_ACCENT));
  });

  it("offers six presets, the default first", () => {
    expect(ACCENT_PRESETS.map((p) => p.hex)).toEqual(["#0A64D6", "#6E56CF", "#1F8A5B", "#C2410C", "#BE185D", "#475569"]);
    expect(ACCENT_PRESETS.map((p) => p.name)).toEqual(["Blue", "Violet", "Green", "Orange", "Pink", "Slate"]);
  });
});

describe("fonts", () => {
  it("font_names_are_quoted_safely: quotes and backslashes are escaped inside one CSS string", () => {
    expect(cssString('Evil"; color: red; x:"')).toBe('"Evil\\"; color: red; x:\\""');
    expect(cssString("Back\\slash")).toBe('"Back\\\\slash"');
    expect(cssString("Segoe UI")).toBe('"Segoe UI"');
  });

  it("font_names_are_quoted_safely: a name with quotes and ; cannot break out of the CSS value", () => {
    applyTheme(theme({ ui_font: 'x"; } body { display: none; } :root { --a: "', code_font: 'Mono"; color: red' }), root);
    // Unsafe names (as validate() rejects them) give the bundled stacks.
    expect(root.style.getPropertyValue("--font-ui")).toBe("");
    expect(root.style.getPropertyValue("--font-code")).toBe("");
    expect(root.style.getPropertyValue("color")).toBe("");
    expect(root.style.getPropertyValue("display")).toBe("");

    // A quote alone is allowed and stays inside the string.
    applyTheme(theme({ ui_font: 'My "Quoted" Font', code_font: "C:\\Fonts" }), root);
    expect(root.style.getPropertyValue("--font-ui")).toBe(`"My \\"Quoted\\" Font", ${UI_FALLBACK}`);
    expect(root.style.getPropertyValue("--font-code")).toBe(`"C:\\\\Fonts", ${CODE_FALLBACK}`);
    const props = [...Array(root.style.length).keys()].map((i) => root.style.item(i));
    expect(props.every((p) => p.startsWith("--")), props.join()).toBe(true);
  });

  it("isSafeFontName mirrors the core rule", () => {
    for (const ok of ["", "Segoe UI", "微软雅黑", 'A "B"', "x".repeat(100)]) expect(isSafeFontName(ok), ok).toBe(true);
    for (const bad of ["a;b", "a{b", "a}b", "a<b", "a\nb", "a\u007fb", "a\u0000b", "a\u0085b", "x".repeat(101)]) expect(isSafeFontName(bad), JSON.stringify(bad)).toBe(false);
    expect(isSafeFontName("é".repeat(100))).toBe(true);
    // Characters, not UTF-16 units, as in Rust.
    expect(isSafeFontName("😀".repeat(100))).toBe(true);
  });

  it("an empty name means the bundled default", () => {
    expect(fontStack("", UI_FALLBACK)).toBeNull();
    expect(fontStack("  ", UI_FALLBACK)).toBeNull();
    expect(fontStack("Segoe UI", UI_FALLBACK)).toBe(`"Segoe UI", ${UI_FALLBACK}`);
    applyTheme(theme({ ui_font: "Segoe UI" }), root);
    applyTheme(theme({ ui_font: "" }), root);
    expect(root.style.getPropertyValue("--font-ui")).toBe("");
  });
});

describe("applyTheme", () => {
  it("theme_mode_sets_data_attribute: light and dark set it, system removes it", () => {
    applyTheme(theme({ theme_mode: "dark" }), root);
    expect(root.getAttribute("data-theme")).toBe("dark");
    applyTheme(theme({ theme_mode: "light" }), root);
    expect(root.getAttribute("data-theme")).toBe("light");
    applyTheme(theme({ theme_mode: "system" }), root);
    expect(root.hasAttribute("data-theme")).toBe(false);
    applyTheme(theme({ theme_mode: "dark" }), root);
    applyTheme(theme({ theme_mode: "bogus" as Theme["theme_mode"] }), root);
    expect(root.hasAttribute("data-theme")).toBe(false);
  });

  it("size_clamped: the text size is 12–20 px, default 15", () => {
    expect(clampFontSize(8)).toBe(12);
    expect(clampFontSize(30)).toBe(20);
    expect(clampFontSize(16.6)).toBe(17);
    expect(clampFontSize(NaN)).toBe(15);
    expect(clampFontSize(18)).toBe(18);
    applyTheme(theme({ font_size: 99 }), root);
    expect(root.style.getPropertyValue("--font-size")).toBe("20px");
    applyTheme(theme({ font_size: 18 }), root);
    expect(root.style.getPropertyValue("--font-size")).toBe("18px");
  });

  it("sets the accent variables on the root", () => {
    applyTheme(theme({ accent: "#6E56CF" }), root);
    const p = accentPalette("#6E56CF");
    for (const [k, v] of Object.entries(p)) expect(root.style.getPropertyValue(k), k).toBe(v);
  });
});

describe("revealWithTheme", () => {
  afterEach(() => vi.useRealTimers());

  it("applies the saved theme, then shows the card", async () => {
    root.setAttribute("data-loading", "");
    let release: (t: Theme) => void = () => {};
    const done = revealWithTheme(new Promise<Theme>((r) => (release = r)), root);
    await Promise.resolve();
    expect(root.hasAttribute("data-loading")).toBe(true);
    release(theme({ theme_mode: "dark", font_size: 18 }));
    await done;
    expect(root.getAttribute("data-theme")).toBe("dark");
    expect(root.style.getPropertyValue("--font-size")).toBe("18px");
    expect(root.hasAttribute("data-loading")).toBe(false);
  });

  it("shows the card with the default look when the settings can't be read", async () => {
    root.setAttribute("data-loading", "");
    await revealWithTheme(Promise.reject(new Error("ipc down")), root);
    expect(root.hasAttribute("data-loading")).toBe(false);
    expect(root.hasAttribute("data-theme")).toBe(false);
  });

  it("never keeps the card hidden for more than a second", async () => {
    vi.useFakeTimers();
    root.setAttribute("data-loading", "");
    void revealWithTheme(new Promise<Theme>(() => {}), root);
    vi.advanceTimersByTime(999);
    expect(root.hasAttribute("data-loading")).toBe(true);
    vi.advanceTimersByTime(1);
    expect(root.hasAttribute("data-loading")).toBe(false);
  });

  it("still shows the card if applying the theme throws; the rejection is the caller's to log", async () => {
    root.setAttribute("data-loading", "");
    vi.spyOn(root.style, "setProperty").mockImplementation(() => {
      throw new Error("bad style");
    });
    await expect(revealWithTheme(Promise.resolve(theme()), root)).rejects.toThrow("bad style");
    expect(root.hasAttribute("data-loading")).toBe(false);
  });
});
