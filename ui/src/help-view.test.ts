// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { helpRows, isHelpOpen, openHelp } from "./help-view";
import { setLanguage } from "./i18n";

const esc = () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));

afterEach(() => {
  esc();
  document.body.replaceChildren();
});

describe("help page", () => {
  it("renders the title and the groups and rows in order", () => {
    void openHelp({ clipboardShortcut: "Ctrl+Alt+T" });
    const panel = document.querySelector(".help-panel")!;
    expect(panel.getAttribute("role")).toBe("dialog");
    expect(panel.querySelector("h2")!.textContent).toBe("Help");
    const titles = [...panel.querySelectorAll("h3")].map((h) => h.textContent);
    expect(titles).toEqual(["Translating", "Output", "Pictures", "Pages", "History page", "Global"]);
    const rows = [...panel.querySelectorAll("tr")].map((tr) => [...tr.children].map((c) => c.textContent));
    expect(rows).toEqual([
      ["Ctrl+Enter", "Translate now and save to history"],
      ["Ctrl+L", "Clear the input (Ctrl+Z brings it back)"],
      ["Ctrl+D", "Switch the source language"],
      ["Ctrl+E", "Next engine"],
      ["Ctrl+M", "Rendered or Markdown view"],
      ["Ctrl+Shift+C", "Copy as Markdown"],
      ["Ctrl+Alt+C", "Copy formatted"],
      ["$…$  $$…$$", "Formulas: kept as written, shown typeset"],
      ["Click a sentence", "Highlight the matching sentence"],
      ["Esc", "Clear the highlight"],
      ["Ctrl+O", "Open a picture"],
      ["Ctrl+V", "Paste a picture (when the clipboard has no text)"],
      ["Space (hold)", "Show the original picture"],
      ["Esc", "Close the picture"],
      ["Ctrl+H", "History"],
      ["F1", "Help"],
      ["Ctrl+,", "Settings"],
      ["Esc", "Close the page"],
      ["↑ / ↓", "Select an entry"],
      ["Enter", "Open it"],
      ["Ctrl+S", "Star or unstar"],
      ["Delete", "Remove it"],
      ["Ctrl+Alt+T", "Turn clipboard translation on or off (works in any app)"],
    ]);
    expect(helpRows().map((g) => g.title)).toEqual(titles.slice(0, 5));
  });

  it("takes focus when it opens", () => {
    void openHelp({ clipboardShortcut: "" });
    expect(document.activeElement).toBe(document.querySelector(".help-panel"));
  });

  it("shows none when the clipboard shortcut is empty", () => {
    void openHelp({ clipboardShortcut: "" });
    const last = [...document.querySelectorAll(".help-panel tr")].pop()!;
    expect(last.children[0].textContent).toBe("none");
  });

  it("Esc closes it and the promise resolves", async () => {
    const done = openHelp({ clipboardShortcut: "" });
    expect(isHelpOpen()).toBe(true);
    esc();
    await done;
    expect(isHelpOpen()).toBe(false);
    expect(document.querySelector(".help-panel")).toBeNull();
  });
});

describe("help page in Chinese", () => {
  afterEach(() => setLanguage("en"));

  it("the heading, groups and rows are Chinese; key names stay", () => {
    setLanguage("zh-Hans");
    void openHelp({ clipboardShortcut: "" });
    const panel = document.querySelector(".help-panel")!;
    expect(panel.getAttribute("aria-label")).toBe("帮助");
    expect(panel.querySelector("h2")!.textContent).toBe("帮助");
    expect([...panel.querySelectorAll("h3")].map((h) => h.textContent)).toEqual(["翻译", "译文", "图片", "页面", "历史记录页面", "全局"]);
    const rows = [...panel.querySelectorAll("tr")].map((tr) => [...tr.children].map((c) => c.textContent));
    expect(rows[0]).toEqual(["Ctrl+Enter", "立即翻译并保存到历史记录"]);
    expect(rows[7]).toEqual(["$…$  $$…$$", "公式：保持原样，排版显示"]);
    expect(rows[12]).toEqual(["按住 Space", "显示原图"]);
    expect(rows.at(-1)).toEqual(["无", "开启或关闭剪贴板翻译（在任何应用中都可用）"]);
  });
});
