// Typed wrappers over the Tauri commands (src-tauri/src/commands.rs) and plugins.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { writeHtml, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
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
}
export interface SettingsDto extends Settings { keys_set: Record<string, boolean> }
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

export const copyMarkdown = (md: string) => writeText(md);
/** Sanitized HTML with the Markdown as the plain-text alternative. */
export const copyFormatted = (html: string, md: string) => writeHtml(html, md);
export const openExternal = (url: string) => openUrl(url);
