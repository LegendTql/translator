// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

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
  proxy_url: null as string | null,
  auto_copy: true,
  theme_mode: "system" as "system" | "light" | "dark",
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
  ui_language: "en" as "system" | "en" | "zh-Hans",
  ui_language_resolved: "en" as "en" | "zh-Hans",
  shortcut_error: null as string | null,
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
  listFonts: vi.fn(async () => ["Arial", "Cascadia Code", "Segoe UI", "Bad;Name"]),
}));

import * as api from "./api";
import { openSettings, remoteHelp, syncClipboardWatch } from "./settings-view";
import { setLanguage } from "./i18n";
import { accentPalette } from "./theme";

const tick = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  document.body.replaceChildren();
  document.documentElement.removeAttribute("data-theme");
  document.documentElement.removeAttribute("style");
  vi.clearAllMocks();
});

const root = document.documentElement;
const section = (title: string) => [...document.body.querySelectorAll("section")].find((s) => s.querySelector("h3")?.textContent === title)!;
const fieldIn = (sec: HTMLElement, label: string) => [...sec.querySelectorAll("label.field, .field")].find((l) => l.querySelector("span")?.textContent === label) as HTMLElement;
const buttonNamed = (name: string) => [...document.body.querySelectorAll("button")].find((b) => b.textContent === name)!;
const press = (el: HTMLElement, init: KeyboardEventInit) => el.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
const esc = () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));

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
    expect(titles).toEqual(["Appearance", "Pair rules", "Fallbacks", "Engines", "Network", "Clipboard", "Pictures", "Behavior"]);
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

  it("Network section edits the proxy and saves it", async () => {
    const closed = openSettings();
    await tick();
    const network = [...document.body.querySelectorAll("section")].find((s) => s.querySelector("h3")?.textContent === "Network")!;
    const label = [...network.querySelectorAll("label.field")].find((l) => l.textContent?.startsWith("Proxy (optional)"))!;
    expect(label).toBeDefined();
    expect(network.querySelector(".help")?.textContent).toBe("Leave empty to use Windows' proxy settings");
    const input = label.querySelector("input")!;
    expect(input.value).toBe("");
    input.value = " http://user:pw@127.0.0.1:7890 ";
    input.dispatchEvent(new Event("input"));
    [...document.body.querySelectorAll("button")].find((b) => b.textContent === "Save")!.click();
    await closed;
    expect(vi.mocked(api.saveSettings).mock.calls[0][0].proxy_url).toBe("http://user:pw@127.0.0.1:7890");
  });

  it("shows a saved proxy and refuses with the backend's message", async () => {
    dto.proxy_url = "socks5://127.0.0.1:1080";
    vi.mocked(api.saveSettings).mockRejectedValueOnce("Proxy must start with http://, https:// or socks5://");
    try {
      const closed = openSettings();
      await tick();
      const label = [...document.body.querySelectorAll("label.field")].find((l) => l.textContent?.startsWith("Proxy (optional)"))!;
      expect(label.querySelector("input")!.value).toBe("socks5://127.0.0.1:1080");
      [...document.body.querySelectorAll("button")].find((b) => b.textContent === "Save")!.click();
      await tick();
      expect(document.body.querySelector(".error")?.textContent).toBe("Proxy must start with http://, https:// or socks5://");
      expect(document.body.querySelector(".overlay")).not.toBeNull();
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
      await closed;
    } finally {
      dto.proxy_url = null;
    }
  });

  describe("Appearance", () => {
    it("renders colour mode, accent swatches, a custom colour, two font selects and the text size", async () => {
      const closed = openSettings();
      await tick();
      const sec = section("Appearance");
      const mode = sec.querySelector('[role="group"][aria-label="Colour mode"]')!;
      expect([...mode.querySelectorAll("button")].map((b) => [b.textContent, b.getAttribute("aria-pressed")])).toEqual([
        ["System", "true"],
        ["Light", "false"],
        ["Dark", "false"],
      ]);
      const swatches = [...sec.querySelectorAll<HTMLInputElement>('input[type="radio"][name="accent"]')];
      // One radiogroup of swatches, the custom colour beside it; no nested .swatches.
      const group = sec.querySelector('[role="radiogroup"][aria-label="Accent"]')!;
      expect(group.querySelectorAll("input")).toHaveLength(6);
      expect(sec.querySelectorAll(".swatches")).toHaveLength(1);
      expect(sec.querySelectorAll(".swatches .swatches")).toHaveLength(0);
      expect(swatches.map((r) => r.getAttribute("aria-label"))).toEqual(["Blue", "Violet", "Green", "Orange", "Pink", "Slate"]);
      expect(swatches.map((r) => r.checked)).toEqual([true, false, false, false, false, false]);
      const custom = sec.querySelector<HTMLInputElement>('input[type="color"]')!;
      expect(custom.getAttribute("aria-label")).toBe("Custom accent colour");
      expect(custom.value).toBe("#0a64d6");
      const uiFont = fieldIn(sec, "Interface font").querySelector("select")!;
      const codeFont = fieldIn(sec, "Code font").querySelector("select")!;
      await tick();
      // The default first, then the system families; names validate() would refuse are left out.
      expect([...uiFont.options].map((o) => [o.value, o.textContent])).toEqual([
        ["", "Default (Inter)"],
        ["Arial", "Arial"],
        ["Cascadia Code", "Cascadia Code"],
        ["Segoe UI", "Segoe UI"],
      ]);
      expect(codeFont.options[0].textContent).toBe("Default (JetBrains Mono)");
      expect(uiFont.value).toBe("");
      const size = fieldIn(sec, "Text size").querySelector<HTMLInputElement>('input[type="range"]')!;
      expect([size.min, size.max, size.step, size.value]).toEqual(["12", "20", "1", "15"]);
      expect(fieldIn(sec, "Text size").querySelector("output")!.textContent).toBe("15");
      esc();
      await closed;
    });

    it("a change previews live; Cancel reverts to the saved theme", async () => {
      const closed = openSettings();
      await tick();
      const sec = section("Appearance");
      [...sec.querySelectorAll("button")].find((b) => b.textContent === "Dark")!.click();
      expect(root.getAttribute("data-theme")).toBe("dark");
      const violet = sec.querySelector<HTMLInputElement>('input[aria-label="Violet"]')!;
      violet.click();
      expect(root.style.getPropertyValue("--accent-strong")).toBe(accentPalette("#6E56CF")["--accent-strong"]);
      expect(sec.querySelector<HTMLInputElement>('input[type="color"]')!.value).toBe("#6e56cf");
      const size = sec.querySelector<HTMLInputElement>('input[type="range"]')!;
      size.value = "18";
      size.dispatchEvent(new Event("input"));
      expect(root.style.getPropertyValue("--font-size")).toBe("18px");
      expect(fieldIn(sec, "Text size").querySelector("output")!.textContent).toBe("18");
      await tick();
      const uiFont = fieldIn(sec, "Interface font").querySelector("select")!;
      uiFont.value = "Segoe UI";
      uiFont.dispatchEvent(new Event("change"));
      expect(root.style.getPropertyValue("--font-ui")).toMatch(/^"Segoe UI", Inter,/);
      buttonNamed("Cancel").click();
      await closed;
      expect(root.hasAttribute("data-theme")).toBe(false);
      expect(root.style.getPropertyValue("--accent-strong")).toBe(accentPalette("#0A64D6")["--accent-strong"]);
      expect(root.style.getPropertyValue("--font-size")).toBe("15px");
      expect(root.style.getPropertyValue("--font-ui")).toBe("");
      expect(api.saveSettings).not.toHaveBeenCalled();
    });

    it("Esc reverts too", async () => {
      const closed = openSettings();
      await tick();
      [...section("Appearance").querySelectorAll("button")].find((b) => b.textContent === "Light")!.click();
      expect(root.getAttribute("data-theme")).toBe("light");
      esc();
      await closed;
      expect(root.hasAttribute("data-theme")).toBe(false);
    });

    it("a custom colour unchecks the presets, previews and is saved with the rest", async () => {
      const closed = openSettings();
      await tick();
      const sec = section("Appearance");
      const custom = sec.querySelector<HTMLInputElement>('input[type="color"]')!;
      custom.value = "#7fd3ff";
      custom.dispatchEvent(new Event("input"));
      expect([...sec.querySelectorAll<HTMLInputElement>('input[name="accent"]')].some((r) => r.checked)).toBe(false);
      expect(root.style.getPropertyValue("--accent-strong")).toBe(accentPalette("#7fd3ff")["--accent-strong"]);
      [...sec.querySelectorAll("button")].find((b) => b.textContent === "Dark")!.click();
      await tick();
      const codeFont = fieldIn(sec, "Code font").querySelector("select")!;
      codeFont.value = "Cascadia Code";
      codeFont.dispatchEvent(new Event("change"));
      buttonNamed("Save").click();
      await closed;
      expect(vi.mocked(api.saveSettings).mock.calls[0][0]).toMatchObject({
        theme_mode: "dark",
        accent: "#7fd3ff",
        ui_font: "",
        code_font: "Cascadia Code",
        font_size: 15,
      });
      // Saved: the preview stays.
      expect(root.getAttribute("data-theme")).toBe("dark");
    });

    it("shows the saved theme, keeping a saved font that is no longer installed", async () => {
      Object.assign(dto, { theme_mode: "light", accent: "#BE185D", ui_font: "Gone Font", font_size: 17 });
      try {
        const closed = openSettings();
        await tick();
        await tick();
        const sec = section("Appearance");
        expect([...sec.querySelectorAll('[aria-label="Colour mode"] button')].find((b) => b.getAttribute("aria-pressed") === "true")!.textContent).toBe("Light");
        expect(sec.querySelector<HTMLInputElement>('input[aria-label="Pink"]')!.checked).toBe(true);
        const uiFont = fieldIn(sec, "Interface font").querySelector("select")!;
        expect(uiFont.value).toBe("Gone Font");
        expect(uiFont.options[1].value).toBe("Gone Font");
        expect(fieldIn(sec, "Text size").querySelector("output")!.textContent).toBe("17");
        esc();
        await closed;
        // Reverting means the saved theme, not the defaults.
        expect(root.getAttribute("data-theme")).toBe("light");
        expect(root.style.getPropertyValue("--font-size")).toBe("17px");
      } finally {
        Object.assign(dto, { theme_mode: "system", accent: "#0A64D6", ui_font: "", font_size: 15 });
      }
    });

    it("layout previews live, is saved with Save and reverts on Cancel", async () => {
      const layoutBtn = (sec: HTMLElement, name: string) => [...sec.querySelectorAll('[aria-label="Layout"] button')].find((b) => b.textContent === name) as HTMLButtonElement;
      let closed = openSettings();
      await tick();
      await tick();
      let sec = section("Appearance");
      expect(layoutBtn(sec, "Stacked").getAttribute("aria-pressed")).toBe("true");
      layoutBtn(sec, "Side by side").click();
      expect(layoutBtn(sec, "Side by side").getAttribute("aria-pressed")).toBe("true");
      expect(root.getAttribute("data-layout")).toBe("side");
      buttonNamed("Cancel").click();
      await closed;
      expect(root.getAttribute("data-layout")).toBe("stacked");
      closed = openSettings();
      await tick();
      await tick();
      sec = section("Appearance");
      layoutBtn(sec, "Side by side").click();
      buttonNamed("Save").click();
      await closed;
      expect(vi.mocked(api.saveSettings).mock.calls[0][0]).toMatchObject({ layout: "side" });
      expect(root.getAttribute("data-layout")).toBe("side");
      root.removeAttribute("data-layout");
    });

    it("if listing fonts fails, the selects offer only the default", async () => {
      vi.mocked(api.listFonts).mockRejectedValueOnce("no fonts");
      const closed = openSettings();
      await tick();
      await tick();
      const sec = section("Appearance");
      for (const label of ["Interface font", "Code font"]) {
        expect(fieldIn(sec, label).querySelector("select")!.options, label).toHaveLength(1);
      }
      esc();
      await closed;
    });
  });

  describe("Clipboard group", () => {
    const save = () => [...document.body.querySelectorAll("button")].find((b) => b.textContent === "Save")!.click();

    it("renders the checkbox, shortcut field and help line, and saves both fields", async () => {
      const closed = openSettings();
      await tick();
      const sec = section("Clipboard");
      expect(sec).toBeDefined();
      expect([...document.body.querySelectorAll("section > h3")].map((h) => h.textContent).indexOf("Clipboard")).toBe(5);
      const box = fieldIn(sec, "Translate copied text").querySelector("input")!;
      expect(box.type).toBe("checkbox");
      expect(box.checked).toBe(false);
      const sc = fieldIn(sec, "Shortcut").querySelector("input")!;
      expect(sc.value).toBe("Ctrl+Alt+T");
      expect(sc.readOnly).toBe(true);
      expect(sc.hasAttribute("data-recorder")).toBe(true);
      expect(sec.querySelector(".help")?.textContent).toBe("Click and press a combination. Backspace removes it. Works from any app.");
      box.checked = true;
      box.dispatchEvent(new Event("change"));
      sc.focus();
      expect(sc.value).toBe("");
      expect(sc.placeholder).toBe("Press a shortcut…");
      press(sc, { code: "KeyA", shiftKey: true, key: "A" });
      expect(sc.value).toBe("");
      press(sc, { code: "KeyG", ctrlKey: true, key: "g" });
      expect(sc.value).toBe("Ctrl+G");
      sc.blur();
      expect(sc.value).toBe("Ctrl+G");
      save();
      await closed;
      expect(vi.mocked(api.saveSettings).mock.calls[0][0]).toMatchObject({ clipboard_watch: true, clipboard_shortcut: "Ctrl+G" });
      expect("shortcut_error" in vi.mocked(api.saveSettings).mock.calls[0][0]).toBe(false);
    });

    it("Backspace clears the shortcut and saves it empty", async () => {
      const closed = openSettings();
      await tick();
      const sc = fieldIn(section("Clipboard"), "Shortcut").querySelector("input")!;
      sc.focus();
      press(sc, { code: "Backspace", key: "Backspace" });
      sc.blur();
      expect(sc.value).toBe("");
      save();
      await closed;
      expect(vi.mocked(api.saveSettings).mock.calls[0][0]).toMatchObject({ clipboard_shortcut: "" });
    });

    it("Esc while recording restores the value and keeps the sheet open; a second Esc closes it", async () => {
      const closed = openSettings();
      await tick();
      const sc = fieldIn(section("Clipboard"), "Shortcut").querySelector("input")!;
      sc.focus();
      press(sc, { code: "KeyG", ctrlKey: true, key: "g" });
      press(sc, { code: "Escape", key: "Escape" });
      expect(sc.value).toBe("Ctrl+Alt+T");
      expect(document.activeElement).not.toBe(sc);
      expect(document.body.querySelector(".settings-panel")).not.toBeNull();
      esc();
      await closed;
      expect(document.body.querySelector(".settings-panel")).toBeNull();
    });

    it("blur with nothing recorded restores the previous value", async () => {
      const closed = openSettings();
      await tick();
      const sc = fieldIn(section("Clipboard"), "Shortcut").querySelector("input")!;
      sc.focus();
      expect(sc.value).toBe("");
      sc.blur();
      expect(sc.value).toBe("Ctrl+Alt+T");
      esc();
      await closed;
    });

    it("shows shortcut_error as a help error line", async () => {
      vi.mocked(api.getSettings).mockResolvedValueOnce({ ...dto, layout: "stacked" as const, shortcut_error: "Can't use Ctrl+Alt+T: another app may already use it" });
      const closed = openSettings();
      await tick();
      const line = section("Clipboard").querySelector(".help.error")!;
      expect(line.textContent).toBe("Can't use Ctrl+Alt+T: another app may already use it");
      esc();
      await closed;
    });

    it("a save error for the shortcut shows like other save errors and keeps the sheet open", async () => {
      vi.mocked(api.saveSettings).mockRejectedValueOnce("\"zzz\" isn't a valid shortcut");
      const closed = openSettings();
      await tick();
      save();
      await tick();
      expect(document.body.querySelector(".settings-panel > .error")!.textContent).toBe("\"zzz\" isn't a valid shortcut");
      esc();
      await closed;
    });

    it("syncClipboardWatch flips the checkbox of an open sheet, so a save sends the new value", async () => {
      const closed = openSettings();
      await tick();
      syncClipboardWatch(true);
      expect(fieldIn(section("Clipboard"), "Translate copied text").querySelector("input")!.checked).toBe(true);
      save();
      await closed;
      expect(vi.mocked(api.saveSettings).mock.calls[0][0].clipboard_watch).toBe(true);
    });

    it("syncClipboardWatch with no sheet open does nothing", () => {
      expect(() => syncClipboardWatch(true)).not.toThrow();
    });

    it("renders the remote connections checkbox, off, with its help line last, and saves it", async () => {
      const closed = openSettings();
      await tick();
      const sec = section("Clipboard");
      const box = fieldIn(sec, "Include remote connections").querySelector("input")!;
      expect(box.type).toBe("checkbox");
      expect(box.checked).toBe(false);
      expect([...sec.querySelectorAll(".help")].at(-1)!.textContent).toBe(remoteHelp());
      box.checked = true;
      box.dispatchEvent(new Event("change"));
      save();
      await closed;
      expect(vi.mocked(api.saveSettings).mock.calls[0][0]).toMatchObject({ clipboard_remote: true, clipboard_watch: false });
    });

    it("shows a saved remote connections setting as checked", async () => {
      vi.mocked(api.getSettings).mockResolvedValueOnce({ ...dto, layout: "stacked" as const, clipboard_remote: true });
      const closed = openSettings();
      await tick();
      expect(fieldIn(section("Clipboard"), "Include remote connections").querySelector("input")!.checked).toBe(true);
      esc();
      await closed;
    });
  });

  describe("Pictures group", () => {
    const save = () => [...document.body.querySelectorAll("button")].find((b) => b.textContent === "Save")!.click();
    const NOTE = "AI mode sends the picture to the AI engine. Windows mode keeps it on this PC; only the text it reads is sent for translation.";

    it("the AI engine select is disabled in Windows mode, and save writes picture_reader and picture_ai_engine", async () => {
      dto.openai_profiles = [{ id: "p1", name: "Vision", base_url: "http://x/v1", model: "m" }] as never;
      try {
        const closed = openSettings();
        await tick();
        const sec = section("Pictures");
        const reader = fieldIn(sec, "Read text with").querySelector("select")!;
        expect([...reader.options].map((o) => [o.value, o.textContent])).toEqual([["windows", "Windows (free, on this PC)"], ["ai", "AI"]]);
        expect(reader.value).toBe("windows");
        const engine = fieldIn(sec, "AI engine").querySelector("select")!;
        expect([...engine.options].map((o) => [o.value, o.textContent])).toEqual([["", "None"], ["claude", "Claude"], ["openai:p1", "Vision"]]);
        expect(engine.value).toBe("");
        expect(engine.disabled).toBe(true);
        expect(sec.querySelector(".help")?.textContent).toBe(NOTE);
        reader.value = "ai";
        reader.dispatchEvent(new Event("change"));
        expect(engine.disabled).toBe(false);
        engine.value = "openai:p1";
        engine.dispatchEvent(new Event("change"));
        save();
        await closed;
        expect(vi.mocked(api.saveSettings).mock.calls[0][0]).toMatchObject({ picture_reader: "ai", picture_ai_engine: "openai:p1" });
      } finally {
        dto.openai_profiles = [];
      }
    });

    it("the AI engine list follows profiles added or removed in the sheet", async () => {
      const closed = openSettings();
      await tick();
      const engine = fieldIn(section("Pictures"), "AI engine").querySelector("select")!;
      expect(engine.options).toHaveLength(2);
      [...document.body.querySelectorAll("button")].find((b) => b.textContent === "Add profile")!.click();
      expect([...engine.options].map((o) => o.textContent)).toEqual(["None", "Claude", "(unnamed profile)"]);
      esc();
      await closed;
    });
  });
});

describe("settings panel in Chinese", () => {
  beforeEach(() => setLanguage("zh-Hans"));
  afterEach(() => setLanguage("en"));

  it("section titles, labels, buttons and help are Chinese", async () => {
    const closed = openSettings();
    await tick();
    const sheet = document.body.querySelector(".settings-panel")!;
    expect(sheet.getAttribute("aria-label")).toBe("设置");
    expect(sheet.querySelector("h2")!.textContent).toBe("设置");
    const titles = [...sheet.querySelectorAll("section > h3")].map((h) => h.textContent);
    expect(titles).toEqual(["外观", "语言对规则", "备用语言", "引擎", "网络", "剪贴板", "图片", "常规"]);
    expect([...sheet.querySelectorAll(":scope > .actions button")].map((b) => b.textContent)).toEqual(["取消", "保存"]);
    expect(fieldIn(section("外观"), "颜色模式")).toBeTruthy();
    expect([...section("外观").querySelectorAll(".toggle button")].map((b) => b.textContent)).toEqual(["跟随系统", "浅色", "深色", "上下", "左右"]);
    expect(section("外观").querySelector<HTMLInputElement>(".swatch")!.title).toBe("蓝色");
    expect(fieldIn(section("引擎"), "Claude API 密钥")).toBeTruthy();
    expect(fieldIn(section("常规"), "自动翻译延迟（毫秒）")).toBeTruthy();
    // Language names in the rule and fallback menus follow the interface language.
    const ruleMenus = [...section("语言对规则").querySelectorAll("select")];
    expect([...ruleMenus[0].options].map((o) => o.textContent)).toEqual(["英语", "中文"]);
    expect([...ruleMenus[1].options].map((o) => o.textContent)).toEqual(["英语（美国）", "简体中文"]);
    esc();
    await closed;
  });
});
