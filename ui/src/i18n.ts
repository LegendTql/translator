// The interface language: the string tables (i18n/*.ts), `t` for text built in code, and `applyStaticText`
// for index.html, whose text is marked with data-i18n, data-i18n-title, data-i18n-aria-label and
// data-i18n-placeholder. English is the source of keys; another language is one more table.
import { en } from "./i18n/en";
import { zhHans } from "./i18n/zh-Hans";

export type MessageKey = keyof typeof en;
export type Language = "en" | "zh-Hans";

const TABLES: Record<Language, Record<MessageKey, string>> = { en, "zh-Hans": zhHans };

let language: Language = "en";

/** Anything but a known language (an older backend sends none) is English. */
export const asLanguage = (l: string | null | undefined): Language => (l === "zh-Hans" ? "zh-Hans" : "en");

export function setLanguage(l: Language): void {
  language = l;
  // Picks the Chinese glyph forms for CJK text, and tells screen readers the page's language.
  if (typeof document !== "undefined") document.documentElement.lang = l;
}

export const currentLanguage = (): Language => language;

/** The text for `key` in the interface language, with each `{name}` replaced by `params.name`. */
export function t(key: MessageKey, params?: Record<string, string | number>): string {
  const text = TABLES[language][key] ?? en[key];
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => (name in params ? String(params[name]) : whole));
}

/** True when `key` is in the tables (for keys built from data, such as language codes). */
export const hasKey = (key: string): key is MessageKey => Object.hasOwn(en, key);

/** A language's name for the menus, by code or tag ("en", "zh-Hans"), in the interface language; `fallback`
 *  (the backend's English name) for a language the tables don't know. */
export function languageName(code: string, fallback: string): string {
  const key = `lang.${code}`;
  return hasKey(key) ? t(key) : fallback;
}

/** The attributes `applyStaticText` fills, by the data attribute that names their key. */
const ATTRIBUTES: [string, string][] = [
  ["data-i18n-title", "title"],
  ["data-i18n-aria-label", "aria-label"],
  ["data-i18n-placeholder", "placeholder"],
];

/** Puts the interface language's text into every marked element under `root`. */
export function applyStaticText(root: ParentNode = document): void {
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n]")) {
    const key = el.getAttribute("data-i18n")!;
    if (hasKey(key)) el.textContent = t(key);
  }
  for (const [data, attr] of ATTRIBUTES) {
    for (const el of root.querySelectorAll<HTMLElement>(`[${data}]`)) {
      const key = el.getAttribute(data)!;
      if (hasKey(key)) el.setAttribute(attr, t(key));
    }
  }
}
