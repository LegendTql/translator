// Settings panel: an in-window modal overlay built with DOM APIs (all text via textContent / value).
import { shortcutFromKey } from "./shortcut";
import * as api from "./api";
import type { OpenAiProfile, Rule, Settings } from "./api";
import { ACCENT_PRESETS, FONT_SIZE_MAX, FONT_SIZE_MIN, applyTheme, clampFontSize, isSafeFontName, type Theme } from "./theme";

/** The editable part of Settings; everything else (version, last_engine) comes from the base. */
export type SettingsRows = Pick<
  Settings,
  | "rules" | "fallback_target" | "fallback_target_alt" | "default_engine" | "debounce_ms" | "claude_model" | "deepseek_model" | "openai_profiles" | "proxy_url" | "auto_copy"
  | "theme_mode" | "accent" | "ui_font" | "code_font" | "font_size" | "layout" | "clipboard_watch" | "clipboard_shortcut"
  | "clipboard_remote"
  | "picture_reader" | "picture_ai_engine"
>;

/** Appends a rule for the first source without one, targeting `fallback`; unchanged if all have one. */
export function addRule(rules: Rule[], sources: string[], fallback: string): Rule[] {
  const free = sources.find((s) => !rules.some((r) => r.source === s));
  return free === undefined ? rules : [...rules, { source: free, target: fallback }];
}

const DEBOUNCE_MIN = 200;
const DEBOUNCE_MAX = 5000;
const DEBOUNCE_DEFAULT = 700;
/** An empty or non-numeric field gives the default; others are clamped to the allowed range. */
export function clampDebounce(v: number): number {
  return Number.isFinite(v) && v !== 0 ? Math.min(DEBOUNCE_MAX, Math.max(DEBOUNCE_MIN, Math.round(v))) : DEBOUNCE_DEFAULT;
}

/** Options for the picture AI engine select: none, Claude, then every profile (saved or not). */
export function pictureEngineChoices(profiles: OpenAiProfile[]): [string, string][] {
  return [["", "None"], ["claude", "Claude"], ...profiles.map((p): [string, string] => [`openai:${p.id}`, p.name.trim() || "(unnamed profile)"])];
}

/** Options for the default-engine select: built-in engines plus every profile (saved or not). */
export function defaultEngineChoices(
  engines: { id: string; name: string }[],
  profiles: OpenAiProfile[],
  current: string,
): { options: [string, string][]; value: string } {
  const options: [string, string][] = [
    ...engines.filter((e) => !e.id.startsWith("openai:")).map((e): [string, string] => [e.id, e.name]),
    ...profiles.map((p): [string, string] => [`openai:${p.id}`, p.name.trim() || "(unnamed profile)"]),
  ];
  return { options, value: options.some(([id]) => id === current) ? current : "google-free" };
}

export function rowsToSettings(base: Settings | api.SettingsDto, rows: SettingsRows): Settings {
  const { keys_set: _keys, shortcut_error: _err, ...plain } = base as Partial<api.SettingsDto> & Settings;
  return {
    ...plain,
    ...rows,
    debounce_ms: clampDebounce(rows.debounce_ms),
    rules: rows.rules.map((r) => ({ ...r })),
    claude_model: rows.claude_model.trim(),
    deepseek_model: rows.deepseek_model.trim(),
    openai_profiles: rows.openai_profiles.map((p) => ({
      id: p.id,
      name: p.name.trim(),
      base_url: p.base_url.trim(),
      model: p.model.trim(),
    })),
    proxy_url: rows.proxy_url?.trim() || null,
    ui_font: rows.ui_font.trim(),
    code_font: rows.code_font.trim(),
    font_size: clampFontSize(rows.font_size),
    clipboard_shortcut: rows.clipboard_shortcut.trim(),
  };
}

const themeOf = (s: Theme): Theme => ({ theme_mode: s.theme_mode, accent: s.accent, ui_font: s.ui_font, code_font: s.code_font, font_size: s.font_size, layout: s.layout });

/** Font select options: the bundled default, then the saved name if it is no longer installed, then the families. */
export function fontChoices(families: string[], current: string, defaultLabel: string): [string, string][] {
  const safe = families.filter((f) => f.trim() !== "" && isSafeFontName(f));
  const missing = current !== "" && !safe.includes(current) ? [current] : [];
  return [["", defaultLabel], ...[...missing, ...safe].map((f): [string, string] => [f, f])];
}

export const keyFieldPlaceholder = (hasKey: boolean): string => (hasKey ? "•••• set" : "");

/** Help line under Settings › Clipboard › Include remote connections. */
export const REMOTE_HELP =
  "Also translate text copied on another computer through a remote connection (Remote Desktop marks it as private). Text a password manager hides from clipboard apps is still ignored.";

export interface SettingsOptions {
  /** Called after settings were saved or a key changed, so the main window can refresh its engines. */
  onSaved?: () => void | Promise<void>;
}

let open = false;
export const isSettingsOpen = (): boolean => open;

let syncWatch: ((on: boolean) => void) | null = null;
/** The clipboard switch changed elsewhere (footer, shortcut): an open sheet follows, so a save keeps it. */
export function syncClipboardWatch(on: boolean): void {
  syncWatch?.(on);
}

function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> = {},
  ...kids: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...kids);
  return node;
}
const field = (label: string, control: HTMLElement) => h("label", { className: "field" }, h("span", { textContent: label }), control);
const select = (options: [string, string][], value: string, onChange: (v: string) => void) => {
  const s = h("select");
  s.append(...options.map(([v, t]) => Object.assign(document.createElement("option"), { value: v, textContent: t })));
  s.value = value;
  s.addEventListener("change", () => onChange(s.value));
  return s;
};
const text = (value: string, onInput: (v: string) => void, type = "text") => {
  const i = h("input", { type, value });
  i.addEventListener("input", () => onInput(i.value));
  return i;
};
const button = (label: string, onClick: () => void, className = "") => {
  const b = h("button", { type: "button", textContent: label, className });
  b.addEventListener("click", onClick);
  return b;
};

interface KeyRow { id: string; has: boolean; input: HTMLInputElement }
const keyRow = (id: string, has: boolean): KeyRow => ({
  id,
  has,
  input: h("input", { type: "password", placeholder: keyFieldPlaceholder(has), autocomplete: "off" }),
});

/** Opens the panel and resolves when it closes (saved or dismissed). */
export async function openSettings(opts: SettingsOptions = {}): Promise<void> {
  if (open) return;
  open = true;
  try {
    // Reading the system fonts takes a moment: the sheet opens without waiting and the font lists fill in.
    const fonts = api.listFonts().catch((err) => {
      console.error("listing fonts failed:", err);
      return [] as string[];
    });
    const [dto, langs, engines] = await Promise.all([api.getSettings(), api.listLanguages(), api.listEngines()]);
    await show(dto, langs, engines, fonts, opts);
  } finally {
    open = false;
  }
}

function show(dto: api.SettingsDto, langs: api.Languages, engines: api.EngineInfo[], fonts: Promise<string[]>, opts: SettingsOptions): Promise<void> {
  return new Promise((resolve) => {
    const sources = langs.sources.map((s) => s.code);
    const sourceOpts = langs.sources.map((s): [string, string] => [s.code, s.name]);
    const targetOpts = langs.targets.map((t): [string, string] => [t.tag, t.name]);
    const original = dto.openai_profiles.map((p) => p.id);

    const rows: SettingsRows = {
      rules: dto.rules.map((r) => ({ ...r })),
      fallback_target: dto.fallback_target,
      fallback_target_alt: dto.fallback_target_alt,
      default_engine: dto.default_engine,
      debounce_ms: dto.debounce_ms,
      claude_model: dto.claude_model,
      deepseek_model: dto.deepseek_model,
      openai_profiles: dto.openai_profiles.map((p) => ({ ...p })),
      proxy_url: dto.proxy_url ?? null,
      auto_copy: dto.auto_copy,
      theme_mode: dto.theme_mode,
      accent: dto.accent,
      ui_font: dto.ui_font,
      code_font: dto.code_font,
      font_size: dto.font_size,
      layout: dto.layout,
      clipboard_watch: dto.clipboard_watch,
      clipboard_shortcut: dto.clipboard_shortcut,
      clipboard_remote: dto.clipboard_remote,
      picture_reader: dto.picture_reader,
      picture_ai_engine: dto.picture_ai_engine,
    };
    // What Cancel and Esc go back to: the theme as last saved.
    let savedTheme = themeOf(dto);
    const hasKey = (id: string) => dto.keys_set[id] === true;
    const keys = { claude: keyRow("claude", hasKey("claude")), deepseek: keyRow("deepseek", hasKey("deepseek")), google: keyRow("google", hasKey("google")), deepl: keyRow("deepl", hasKey("deepl")) };
    const profileKeys = new Map<string, KeyRow>();
    const profileKey = (p: OpenAiProfile) => {
      let k = profileKeys.get(p.id);
      if (!k) profileKeys.set(p.id, (k = keyRow(`openai:${p.id}`, hasKey(`openai:${p.id}`))));
      return k;
    };

    const error = h("div", { className: "error", role: "alert", hidden: true });
    const showError = (msg: string) => {
      error.textContent = msg;
      error.hidden = msg === "";
    };

    const defaultSelect = h("select");
    defaultSelect.addEventListener("change", () => (rows.default_engine = defaultSelect.value));
    const rulesBox = h("div", { className: "rules" });
    const profilesBox = h("div", { className: "profiles" });
    const addRuleBtn = button("Add rule", () => {
      rows.rules = addRule(rows.rules, sources, rows.fallback_target);
      drawRules();
    });

    function drawRules(): void {
      const move = (i: number, d: number) => {
        const j = i + d;
        if (j < 0 || j >= rows.rules.length) return;
        [rows.rules[i], rows.rules[j]] = [rows.rules[j], rows.rules[i]];
        drawRules();
      };
      rulesBox.replaceChildren(
        ...rows.rules.map((r, i) =>
          h("div", { className: "row" },
            select(sourceOpts, r.source, (v) => (r.source = v)),
            h("span", { textContent: "→" }),
            select(targetOpts, r.target, (v) => (r.target = v)),
            button("↑", () => move(i, -1), "icon"),
            button("↓", () => move(i, 1), "icon"),
            button("Remove", () => {
              rows.rules.splice(i, 1);
              drawRules();
            }),
          ),
        ),
      );
      addRuleBtn.disabled = sources.every((s) => rows.rules.some((r) => r.source === s));
    }

    const removeKeyLink = (k: KeyRow, redraw?: () => void) =>
      k.has
        ? button("Remove key", async () => {
            try {
              await api.setApiKey(k.id, null);
              k.has = false;
              k.input.placeholder = keyFieldPlaceholder(false);
              redraw?.();
              await opts.onSaved?.();
            } catch (err) {
              showError(String(err));
            }
          }, "link")
        : null;

    const keyField = (label: string, k: KeyRow) => {
      const wrap = h("div", { className: "keyline" }, k.input);
      const draw = () => {
        wrap.replaceChildren(k.input);
        const link = removeKeyLink(k, draw);
        if (link) wrap.append(link);
      };
      draw();
      return field(label, wrap);
    };

    function drawProfiles(): void {
      profilesBox.replaceChildren(
        ...rows.openai_profiles.map((p, i) => {
          const k = profileKey(p);
          const keyWrap = h("div", { className: "keyline" }, k.input);
          const link = removeKeyLink(k, drawProfiles);
          if (link) keyWrap.append(link);
          return h("div", { className: "profile" },
            field("Name", text(p.name, (v) => ((p.name = v), drawEngineChoices()))),
            field("Base URL", text(p.base_url, (v) => (p.base_url = v))),
            field("Model", text(p.model, (v) => (p.model = v))),
            field("API key (optional)", keyWrap),
            button("Remove profile", () => {
              rows.openai_profiles.splice(i, 1);
              drawProfiles();
              drawEngineChoices();
            }),
          );
        }),
      );
    }

    // Pictures: who reads the text; the AI engine counts only in AI mode.
    const readerSelect = select([["windows", "Windows (free, on this PC)"], ["ai", "AI"]], rows.picture_reader, (v) => {
      rows.picture_reader = v;
      aiEngineSelect.disabled = v !== "ai";
    });
    const aiEngineSelect = h("select");
    aiEngineSelect.disabled = rows.picture_reader !== "ai";
    aiEngineSelect.addEventListener("change", () => (rows.picture_ai_engine = aiEngineSelect.value || null));
    function drawAiEngine(): void {
      const options = pictureEngineChoices(rows.openai_profiles);
      aiEngineSelect.replaceChildren(...options.map(([v, t]) => Object.assign(document.createElement("option"), { value: v, textContent: t })));
      // A removed profile is no longer a choice.
      if (!options.some(([id]) => id === rows.picture_ai_engine)) rows.picture_ai_engine = null;
      aiEngineSelect.value = rows.picture_ai_engine ?? "";
    }
    // Profiles feed both engine lists.
    const drawEngineChoices = () => {
      drawDefault();
      drawAiEngine();
    };

    drawRules();
    drawProfiles();
    drawEngineChoices();

    const proxy = text(rows.proxy_url ?? "", (v) => (rows.proxy_url = v));
    Object.assign(proxy, { placeholder: "e.g. http://127.0.0.1:7890", autocomplete: "off", spellcheck: false });

    const debounce = h("input", { type: "number", min: "200", max: "5000", step: "100", value: String(rows.debounce_ms) });
    debounce.addEventListener("input", () => (rows.debounce_ms = Number(debounce.value)));

    const autoCopy = h("input", { type: "checkbox", checked: rows.auto_copy });
    autoCopy.addEventListener("change", () => (rows.auto_copy = autoCopy.checked));

    const watch = h("input", { type: "checkbox", checked: rows.clipboard_watch });
    watch.addEventListener("change", () => (rows.clipboard_watch = watch.checked));
    syncWatch = (on) => {
      rows.clipboard_watch = on;
      watch.checked = on;
    };
    const remote = h("input", { type: "checkbox", checked: rows.clipboard_remote });
    remote.addEventListener("change", () => (rows.clipboard_remote = remote.checked));
    // The shortcut field records a key press instead of taking typed text.
    const shortcut = h("input", { type: "text", value: rows.clipboard_shortcut, readOnly: true });
    shortcut.dataset.recorder = "";
    shortcut.autocomplete = "off";
    let previous = rows.clipboard_shortcut;
    let recorded = false;
    const setShortcut = (v: string) => {
      rows.clipboard_shortcut = v;
      shortcut.value = v;
    };
    shortcut.addEventListener("focus", () => {
      previous = rows.clipboard_shortcut;
      recorded = false;
      shortcut.value = "";
      shortcut.placeholder = "Press a shortcut…";
    });
    shortcut.addEventListener("blur", () => {
      if (!recorded) setShortcut(previous);
      shortcut.placeholder = "";
    });
    shortcut.addEventListener("keydown", (e) => {
      if (e.key === "Tab") return;
      if (e.key === "Escape") {
        setShortcut(previous);
        recorded = true;
        shortcut.blur();
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      e.preventDefault();
      if (e.key === "Backspace" || e.key === "Delete") {
        setShortcut("");
        recorded = true;
        return;
      }
      const combo = shortcutFromKey(e);
      if (combo) {
        setShortcut(combo);
        recorded = true;
      }
    });

    // ---- Appearance: every change previews on the whole window at once ----
    const preview = () => applyTheme(themeOf(rows));

    const modes: [Theme["theme_mode"], string][] = [["system", "System"], ["light", "Light"], ["dark", "Dark"]];
    const modeGroup = h("div", { className: "toggle", role: "group", ariaLabel: "Colour mode" });
    const modeButtons = modes.map(([value, label]) =>
      button(label, () => {
        rows.theme_mode = value;
        drawMode();
        preview();
      }),
    );
    modeGroup.append(...modeButtons);
    const drawMode = () => modeButtons.forEach((b, i) => b.setAttribute("aria-pressed", String(modes[i][0] === rows.theme_mode)));
    drawMode();

    const layouts: [Theme["layout"], string][] = [["stacked", "Stacked"], ["side", "Side by side"]];
    const layoutGroup = h("div", { className: "toggle", role: "group", ariaLabel: "Layout" });
    const layoutButtons = layouts.map(([value, label]) =>
      button(label, () => {
        rows.layout = value;
        drawLayout();
        preview();
      }),
    );
    layoutGroup.append(...layoutButtons);
    const drawLayout = () => layoutButtons.forEach((b, i) => b.setAttribute("aria-pressed", String(layouts[i][0] === rows.layout)));
    drawLayout();

    const custom = h("input", { type: "color", className: "custom-accent", title: "Custom colour" });
    custom.setAttribute("aria-label", "Custom accent colour");
    const swatches = ACCENT_PRESETS.map((p) => {
      const r = h("input", { type: "radio", name: "accent", value: p.hex, className: "swatch", title: p.name });
      r.setAttribute("aria-label", p.name);
      r.style.setProperty("--swatch", p.hex);
      r.addEventListener("change", () => {
        if (!r.checked) return;
        rows.accent = p.hex;
        drawAccent();
        preview();
      });
      return r;
    });
    custom.addEventListener("input", () => {
      rows.accent = custom.value;
      drawAccent();
      preview();
    });
    function drawAccent(): void {
      swatches.forEach((r) => (r.checked = r.value.toLowerCase() === rows.accent.toLowerCase()));
      custom.value = /^#[0-9a-f]{6}$/i.test(rows.accent) ? rows.accent.toLowerCase() : "#0a64d6";
    }
    drawAccent();
    const accentRow = h("div", { className: "accent-row" }, h("div", { className: "swatches", role: "radiogroup", ariaLabel: "Accent" }, ...swatches), custom);

    const fontSelect = (key: "ui_font" | "code_font", defaultLabel: string) => {
      const s = h("select");
      const fill = (families: string[]) => {
        s.replaceChildren(...fontChoices(families, rows[key], defaultLabel).map(([v, t]) => Object.assign(document.createElement("option"), { value: v, textContent: t })));
        s.value = rows[key];
      };
      fill([]);
      void fonts.then(fill);
      s.addEventListener("change", () => {
        rows[key] = s.value;
        preview();
      });
      return s;
    };

    const sizeValue = h("output", { textContent: String(rows.font_size) });
    const size = h("input", { type: "range", min: String(FONT_SIZE_MIN), max: String(FONT_SIZE_MAX), step: "1", value: String(rows.font_size) });
    size.setAttribute("aria-label", "Text size");
    size.addEventListener("input", () => {
      rows.font_size = clampFontSize(Number(size.value));
      sizeValue.textContent = String(rows.font_size);
      preview();
    });

    function drawDefault(): void {
      const { options, value } = defaultEngineChoices(engines, rows.openai_profiles, rows.default_engine);
      defaultSelect.replaceChildren(...options.map(([v, t]) => Object.assign(document.createElement("option"), { value: v, textContent: t })));
      defaultSelect.value = value;
      rows.default_engine = value;
    }

    const saveBtn = button("Save", () => void save().catch((err) => showError(String(err))), "primary");
    const cancelBtn = button("Cancel", () => close());
    // A sheet: titled sections, each with its rows in an inset group.
    const group = (title: string, ...kids: (Node | string)[]) =>
      h("section", {}, h("h3", { textContent: title }), h("div", { className: "group" }, ...kids));
    const panel = h("div", { className: "settings-panel sheet", role: "dialog", ariaModal: "true", ariaLabel: "Settings" },
      h("h2", { textContent: "Settings" }),
      group("Appearance",
        h("div", { className: "field" }, h("span", { textContent: "Colour mode" }), h("div", {}, modeGroup)),
        h("div", { className: "field" }, h("span", { textContent: "Layout" }), h("div", {}, layoutGroup)),
        h("div", { className: "field" }, h("span", { textContent: "Accent" }), accentRow),
        field("Interface font", fontSelect("ui_font", "Default (Inter)")),
        field("Code font", fontSelect("code_font", "Default (JetBrains Mono)")),
        field("Text size", h("div", { className: "range" }, size, sizeValue)),
      ),
      group("Pair rules", rulesBox, h("div", { className: "row end" }, addRuleBtn)),
      group("Fallbacks",
        h("p", { className: "help", textContent: "Used when there is no rule or the language isn't recognized. The second one is used when the text is already in the first one's language." }),
        field("First", select(targetOpts, rows.fallback_target, (v) => (rows.fallback_target = v))),
        field("Second", select(targetOpts, rows.fallback_target_alt, (v) => (rows.fallback_target_alt = v))),
      ),
      group("Engines",
        keyField("Claude API key", keys.claude),
        field("Claude model", text(rows.claude_model, (v) => (rows.claude_model = v))),
        keyField("DeepSeek API key", keys.deepseek),
        field("DeepSeek model", text(rows.deepseek_model, (v) => (rows.deepseek_model = v))),
        keyField("Google Cloud API key", keys.google),
        keyField("DeepL API key", keys.deepl),
        h("h4", { textContent: "OpenAI-compatible profiles" }),
        profilesBox,
        h("div", { className: "row end" },
          button("Add profile", () => {
            rows.openai_profiles.push({ id: crypto.randomUUID(), name: "", base_url: "", model: "" });
            drawProfiles();
            drawEngineChoices();
          }),
        ),
      ),
      group("Network",
        field("Proxy (optional)", proxy),
        h("p", { className: "help", textContent: "Leave empty to use Windows' proxy settings" }),
      ),
      group("Clipboard",
        field("Translate copied text", watch),
        field("Shortcut", shortcut),
        h("p", { className: "help", textContent: "Click and press a combination. Backspace removes it. Works from any app." }),
        ...(dto.shortcut_error ? [h("p", { className: "help error", role: "alert", textContent: dto.shortcut_error })] : []),
        field("Include remote connections", remote),
        h("p", { className: "help", textContent: REMOTE_HELP }),
      ),
      group("Pictures",
        field("Read text with", readerSelect),
        field("AI engine", aiEngineSelect),
        h("p", { className: "help", textContent: "AI mode sends the picture to the AI engine. Windows mode keeps it on this PC; only the text it reads is sent for translation." }),
      ),
      group("Behavior",
        field("Debounce (ms)", debounce),
        field("Default engine", defaultSelect),
        field("Copy result automatically", autoCopy),
      ),
      error,
      h("div", { className: "actions" }, cancelBtn, saveBtn),
    );
    const overlay = h("div", { className: "overlay" }, panel);
    // The window can be dragged by the scrim (direct hits only, so the sheet's controls are not a drag region).
    overlay.setAttribute("data-tauri-drag-region", "");
    // The sheet starts below the header, whose window buttons stay above the scrim (styles.css). The text
    // size preview changes the header's height.
    const bar = document.querySelector<HTMLElement>("header.bar");
    const fitBelowBar = () => bar && overlay.style.setProperty("--bar-h", `${bar.offsetHeight}px`);
    fitBelowBar();
    const barSize = bar && typeof ResizeObserver === "function" ? new ResizeObserver(fitBelowBar) : null;
    if (bar) barSize?.observe(bar);

    function close(): void {
      syncWatch = null;
      barSize?.disconnect();
      // Unsaved appearance changes were only a preview.
      applyTheme(savedTheme);
      document.removeEventListener("keydown", onEsc, true);
      overlay.remove();
      resolve();
    }
    function onEsc(e: KeyboardEvent): void {
      if (e.key !== "Escape") return;
      if ((e.target as HTMLElement | null)?.hasAttribute?.("data-recorder")) return;
      e.preventDefault();
      close();
    }

    let base: Settings | api.SettingsDto = dto;

    async function save(): Promise<void> {
      saveBtn.disabled = true;
      showError("");
      try {
        const next = rowsToSettings(base, rows);
        try {
          await api.saveSettings(next);
        } catch (err) {
          showError(String(err));
          return;
        }
        savedTheme = themeOf(next);
        // Settings are saved; apply key changes (new profiles exist now), then tell the main window.
        let failure = "";
        try {
          const jobs: [string, string | null][] = [];
          for (const k of [keys.claude, keys.deepseek, keys.google, keys.deepl]) if (k.input.value !== "") jobs.push([k.id, k.input.value]);
          for (const p of rows.openai_profiles) {
            const v = profileKey(p).input.value;
            if (v !== "") jobs.push([`openai:${p.id}`, v]);
          }
          for (const id of original) if (!rows.openai_profiles.some((p) => p.id === id)) jobs.push([`openai:${id}`, null]);
          for (const [id, key] of jobs) await api.setApiKey(id, key);
        } catch (err) {
          failure = `Settings saved, but a key could not be updated: ${String(err)}`;
        }
        try {
          await opts.onSaved?.();
        } catch (err) {
          failure ||= `Settings saved, but the main window could not refresh: ${String(err)}`;
        }
        try {
          // onSaved may have changed last_engine; a retry must not overwrite it with a stale value.
          base = await api.getSettings();
        } catch (err) {
          failure ||= `Settings saved, but they could not be reloaded: ${String(err)}`;
        }
        if (failure) {
          showError(failure);
          return;
        }
        close();
      } finally {
        saveBtn.disabled = false;
      }
    }

    document.addEventListener("keydown", onEsc, true);
    document.body.append(overlay);
    (panel.querySelector("button, select, input") as HTMLElement | null)?.focus();
  });
}
