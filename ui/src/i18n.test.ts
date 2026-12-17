// @vitest-environment jsdom
/// <reference types="vite/client" />
import html from "../index.html?raw";
import { afterEach, describe, expect, it } from "vitest";
import { applyStaticText, asLanguage, currentLanguage, setLanguage, t, type MessageKey } from "./i18n";
import { en } from "./i18n/en";
import { zhHans } from "./i18n/zh-Hans";

afterEach(() => setLanguage("en"));

const params = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

/** Product, engine, format and key names, which stay as they are in every language. */
const ALLOWED = new Set(["Markdown", "Translator", "→"]);

describe("i18n", () => {
  it("t returns English by default and Chinese after setLanguage", () => {
    expect(currentLanguage()).toBe("en");
    expect(t("main.historyTitle")).toBe("History (Ctrl+H)");
    setLanguage("zh-Hans");
    expect(currentLanguage()).toBe("zh-Hans");
    expect(t("main.historyTitle")).toBe("历史记录（Ctrl+H）");
    expect(document.documentElement.lang).toBe("zh-Hans");
    setLanguage("en");
    expect(t("main.historyTitle")).toBe("History (Ctrl+H)");
  });

  it("the clipboard marker says what it switches, on and off", () => {
    expect([t("clip.on"), t("clip.off")]).toEqual(["● Clipboard on", "Clipboard off"]);
    setLanguage("zh-Hans");
    expect([t("clip.on"), t("clip.off")]).toEqual(["● 剪贴板翻译", "剪贴板翻译：关"]);
  });

  it("params are substituted", () => {
    expect(t("main.engineNoKey", { name: "Claude" })).toBe("Claude (no key)");
    // A missing parameter stays as it is; a value is not searched for parameters.
    expect(t("main.engineNoKey")).toBe("{name} (no key)");
    expect(t("main.engineNoKey", { name: "{name}" })).toBe("{name} (no key)");
    setLanguage("zh-Hans");
    expect(t("main.engineNoKey", { name: "Claude" })).toBe("Claude（未设置密钥）");
  });

  it("anything but zh-Hans is English", () => {
    expect(asLanguage("zh-Hans")).toBe("zh-Hans");
    for (const l of ["en", "", null, undefined, "zh", "fr"]) expect(asLanguage(l)).toBe("en");
  });

  it("applyStaticText fills text, title, aria-label and placeholder", () => {
    document.body.innerHTML = `
      <span id="a" data-i18n="main.busy">x</span>
      <button id="b" data-i18n-title="main.historyTitle" data-i18n-aria-label="main.history">y</button>
      <textarea id="c" data-i18n-placeholder="main.inputPlaceholder"></textarea>
      <span id="d" data-i18n="no.such.key">kept</span>`;
    setLanguage("zh-Hans");
    applyStaticText();
    const byId = (id: string) => document.getElementById(id)!;
    expect(byId("a").textContent).toBe(zhHans["main.busy"]);
    expect(byId("b").title).toBe("历史记录（Ctrl+H）");
    expect(byId("b").getAttribute("aria-label")).toBe("历史记录");
    expect(byId("b").textContent).toBe("y");
    expect(byId("c").getAttribute("placeholder")).toBe(zhHans["main.inputPlaceholder"]);
    expect(byId("d").textContent).toBe("kept");
    setLanguage("en");
    applyStaticText();
    expect(byId("a").textContent).toBe("translating…");
    expect(byId("b").title).toBe("History (Ctrl+H)");
  });

  it("every key's params match across languages", () => {
    for (const key of Object.keys(en) as MessageKey[]) {
      expect(params(zhHans[key]), key).toEqual(params(en[key]));
    }
  });

  it("every Chinese string is written in Chinese", () => {
    for (const key of Object.keys(en) as MessageKey[]) {
      const zh = zhHans[key];
      if (ALLOWED.has(en[key]) || en[key] === zh) continue;
      expect(zh, key).toMatch(/[一-鿿]/);
    }
  });

  it("Chinese sentences use full-width punctuation", () => {
    for (const key of Object.keys(en) as MessageKey[]) {
      expect(zhHans[key], key).not.toMatch(/[\u4e00-\u9fff][,:;()?!.]|[,:;(?!][\u4e00-\u9fff]/);
    }
  });

  it("index.html has no visible English text outside data-i18n", () => {
    document.documentElement.innerHTML = new DOMParser().parseFromString(html, "text/html").documentElement.innerHTML;
    setLanguage("zh-Hans");
    applyStaticText();
    const english = new Set(Object.values(en));
    const left: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const text = n.textContent!.trim();
      if (/[A-Za-z]/.test(text) && !ALLOWED.has(text) && !/[\u4e00-\u9fff]/.test(text)) left.push(`text: ${text}`);
    }
    for (const el of document.body.querySelectorAll("*")) {
      for (const attr of ["title", "aria-label", "placeholder"]) {
        const v = el.getAttribute(attr);
        if (v !== null && /[A-Za-z]/.test(v) && !ALLOWED.has(v) && !/[一-鿿]/.test(v)) left.push(`${attr}: ${v}`);
      }
    }
    expect(left).toEqual([]);
    // And every marked element got its text from the table.
    for (const el of document.querySelectorAll("[data-i18n]")) {
      if (!ALLOWED.has(el.textContent!)) expect(english.has(el.textContent!), el.outerHTML).toBe(false);
    }
  });
});
