// Typed wrappers over the Tauri commands (src-tauri/src/commands.rs) and plugins.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { writeHtml, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import { noteWritten } from "./clipboard";
import type { SourceChoice, Update } from "./state";

export interface Rule { source: string; target: string }
export interface OpenAiProfile { id: string; name: string; base_url: string; model: string }
export interface Settings {
  version: number;
  rules: Rule[];
  fallback_target: string;
  fallback_target_alt: string;
  default_engine: string;
  last_engine: string | null;
  debounce_ms: number;
  claude_model: string;
  deepseek_model: string;
  openai_profiles: OpenAiProfile[];
  /** Manual proxy for all engines; `null` uses the system proxy. */
  proxy_url: string | null;
  /** Copy the Markdown result when a translation finishes. */
  auto_copy: boolean;
  theme_mode: "system" | "light" | "dark";
  /** `#RRGGBB`. */
  accent: string;
  /** Font family names; empty means the bundled Inter / JetBrains Mono. */
  ui_font: string;
  code_font: string;
  /** Input and output text size in px, 12–20 (default 15); the rest of the UI scales with it. */
  font_size: number;
  /** Input over output, or input left and output right (stacked below 760 px). */
  layout: "stacked" | "side";
  /** Translate text copied in other apps. */
  clipboard_watch: boolean;
  /** Global shortcut that toggles `clipboard_watch`; empty for none. */
  clipboard_shortcut: string;
  /** Also translate text Remote Desktop brings over from another computer. */
  clipboard_remote: boolean;
  /** Who reads the text in a picture: Windows OCR or the AI engine. */
  picture_reader: string;
  /** `null`, `"claude"` or `"openai:<profile id>"`. */
  picture_ai_engine: string | null;
  /** Interface language: follow Windows, English or Simplified Chinese. */
  ui_language: "system" | "en" | "zh-Hans";
}
export interface SettingsDto extends Settings {
  keys_set: Record<string, boolean>;
  /** Why the saved shortcut is not registered, if it is not. Never saved. */
  shortcut_error: string | null;
  /** `ui_language` with "Follow Windows" resolved. Never saved. */
  ui_language_resolved: "en" | "zh-Hans";
}
export interface Languages {
  sources: { code: string; name: string }[];
  targets: { tag: string; name: string; base: string }[];
}
export interface EngineInfo { id: string; name: string; hasKey: boolean; needsKey: boolean }
export interface Detection { top: string | null; ranked: string[] }

export const getSettings = () => invoke<SettingsDto>("get_settings");
export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });
/** `null` or a blank key deletes the stored key. */
export const setApiKey = (engine: string, key: string | null) => invoke<void>("set_api_key", { engine, key });
export const listLanguages = () => invoke<Languages>("list_languages");
export const listEngines = () => invoke<EngineInfo[]>("list_engines");
export const detect = (text: string) => invoke<Detection>("detect", { text });
export const resolve = (source: SourceChoice) => invoke<string>("resolve", { source });
/** Returns at once; progress arrives through `onTranslation`. */
export const translate = (seq: number, engine: string, text: string, source: SourceChoice, target: string) =>
  invoke<void>("translate", { seq, engine, text, source, target });
export const cancel = () => invoke<void>("cancel");
/** Installed font family names, sorted and deduplicated. */
export const listFonts = () => invoke<string[]>("list_fonts");
export const setLastEngine = (engine: string) => invoke<void>("set_last_engine", { engine });

export function onTranslation(cb: (seq: number, u: Update) => void): Promise<UnlistenFn> {
  return listen<{ seq: number; update: Update }>("translation", (e) => cb(e.payload.seq, e.payload.update));
}

export const setClipboardWatch = (on: boolean) => invoke<void>("set_clipboard_watch", { on });
export function onClipboardText(cb: (text: string) => void): Promise<UnlistenFn> {
  return listen<{ text: string }>("clipboard-text", (e) => cb(e.payload.text));
}
export function onClipboardWatch(cb: (e: { on: boolean }) => void): Promise<UnlistenFn> {
  return listen<{ on: boolean }>("clipboard-watch", (e) => cb(e.payload));
}

// Our own writes are noted first, so the clipboard watcher does not translate them back.
export const copyMarkdown = (md: string) => (noteWritten(md), writeText(md));
/** Sanitized HTML with the Markdown as the plain-text alternative. */
export const copyFormatted = (html: string, md: string) => (noteWritten(md), writeHtml(html, md));
export const openExternal = (url: string) => openUrl(url);

export interface HistoryEntry { id: string; created_at: number; source_text: string; output: string; source: string; target: string; engine: string; starred: boolean; from_picture: boolean }
export type NewHistoryEntry = Pick<HistoryEntry, "source_text" | "output" | "source" | "target" | "engine" | "from_picture">;
export const listHistory = () => invoke<HistoryEntry[]>("history_list");
export const saveHistory = (entry: NewHistoryEntry) => invoke<HistoryEntry>("history_save", { entry });
export const starHistory = (id: string, starred: boolean) => invoke<void>("history_star", { id, starred });
export const deleteHistory = (id: string) => invoke<void>("history_delete", { id });

export interface PicRect { x: number; y: number; w: number; h: number }
/** `label`: the reading made it a label in a figure (see `picture_translate`). */
export interface PicParagraph { rect: PicRect; text: string; label?: boolean }
/** Rects are in the pixels of the PNG that was sent; `angle` is the text skew in degrees. */
export interface ReadResult { paragraphs: PicParagraph[]; angle: number; chinese_missing: boolean }
export interface AiPicture {
  source: string | null;
  target: string;
  /** `rect` is `[x0, y0, x1, y1]` on a 0-1000 grid; a `null` translation is left unpainted. */
  paragraphs: { rect: [number, number, number, number]; text: string; translation: string | null }[];
}

export const readPicture = (png: Uint8Array) => invoke<ReadResult>("picture_read", png);
/** A `null` entry means leave that paragraph unpainted. */
export const translateParagraphs = (engine: string, paragraphs: string[], source: SourceChoice, target: string, labels: boolean[]) =>
  invoke<(string | null)[]>("picture_translate", { engine, paragraphs, labels, source, target });
export const aiPicture = (jpeg: Uint8Array, target: string | "auto") =>
  invoke<AiPicture>("picture_ai", jpeg, { headers: { "x-target": target } });
/** Resolves false when the user cancels the save dialog. */
export const savePicture = (png: Uint8Array, fileName: string) =>
  invoke<boolean>("picture_save", png, { headers: { "x-file-name": encodeURIComponent(fileName) } });
