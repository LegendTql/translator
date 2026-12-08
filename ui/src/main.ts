// Wiring: holds the state, runs effects, renders, handles shortcuts. Logic lives in state.ts / render.ts.
import * as api from "./api";
import { copyPayloads, renderMarkdown } from "./render";
import { isSettingsOpen, openSettings } from "./settings-view";
import { initial, statusText, update, type Effect, type Event, type State } from "./state";

const NO_ENGINE = "Set up an engine in Settings (Ctrl+,) to start translating.";
const STREAM_RENDER_MS = 100;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const el = {
  status: $<HTMLSpanElement>("status"),
  hint: $<HTMLSpanElement>("status-hint"),
  target: $<HTMLSelectElement>("target"),
  engine: $<HTMLSelectElement>("engine"),
  settings: $<HTMLButtonElement>("settings"),
  input: $<HTMLTextAreaElement>("input"),
  output: $<HTMLDivElement>("output"),
  viewRendered: $<HTMLButtonElement>("view-rendered"),
  viewMarkdown: $<HTMLButtonElement>("view-markdown"),
  copy: $<HTMLButtonElement>("copy"),
  copyFormatted: $<HTMLButtonElement>("copy-formatted"),
  error: $<HTMLDivElement>("error"),
  truncated: $<HTMLDivElement>("truncated"),
  notices: $<HTMLUListElement>("notices"),
};

let state: State = initial([], "");
let langs: api.Languages = { sources: [], targets: [] };
let debounceMs = 700;
let debounceTimer: ReturnType<typeof setTimeout> | undefined;

function dispatch(e: Event): void {
  const [next, effects] = update(state, e);
  state = next;
  effects.forEach(run);
  render();
}

function run(fx: Effect): void {
  const fail = (err: unknown) => console.error(`${fx.type} failed:`, err);
  switch (fx.type) {
    case "scheduleDebounce":
      clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => dispatch({ type: "debounceFired" }), debounceMs);
      return;
    case "cancelDebounce":
      clearTimeout(debounceTimer);
      return;
    case "detect":
      api.detect(fx.text).then((detection) => {
        if (state.text === fx.text) dispatch({ type: "detected", detection });
      }, fail);
      return;
    case "resolve":
      api.resolve(fx.source).then((target) => dispatch({ type: "resolved", target, source: fx.source, text: fx.text }), fail);
      return;
    case "translate": {
      const error = (message: string) => dispatch({ type: "translation", seq: fx.seq, update: { kind: "error", message } });
      if (!fx.engine) return error(NO_ENGINE);
      api.translate(fx.seq, fx.engine, fx.text, fx.source, fx.target).catch((err) => error(String(err)));
      return;
    }
    case "cancel":
      api.cancel().catch(fail);
      return;
    case "saveLastEngine":
      api.setLastEngine(fx.engine).catch(fail);
      return;
  }
}

// ---- Rendering ----

const langName = (code: string) => langs.sources.find((l) => l.code === code)?.name ?? code;
const targetName = (tag: string) => langs.targets.find((t) => t.tag === tag)?.name ?? tag;

function render(): void {
  const status = statusText(state, { lang: langName, target: targetName });
  el.status.textContent = status + (state.busy ? " · translating…" : "");
  el.hint.hidden = status === "" || (state.detection?.ranked.length ?? 0) < 2;
  el.target.value = state.target ?? "";
  el.engine.value = state.engine;
  el.viewRendered.setAttribute("aria-pressed", String(state.view === "rendered"));
  el.viewMarkdown.setAttribute("aria-pressed", String(state.view === "markdown"));
  const noOutput = state.output === "" || !state.engine;
  el.copy.disabled = noOutput;
  el.copyFormatted.disabled = noOutput;
  el.error.hidden = state.error === null || !state.engine;
  el.error.textContent = state.error ?? "";
  el.truncated.hidden = !state.truncated;
  el.notices.replaceChildren(...state.notices.map((n) => Object.assign(document.createElement("li"), { textContent: n })));
  renderOutput();
}

// While streaming, the output is re-rendered at most every STREAM_RENDER_MS.
let paintedKey: string | null = null;
let lastPaint = 0;
let paintTimer: ReturnType<typeof setTimeout> | undefined;

function renderOutput(): void {
  const key = `${state.engine ? "" : "none"}|${state.view}|${state.output}`;
  if (key === paintedKey) return;
  const wait = state.busy ? lastPaint + STREAM_RENDER_MS - performance.now() : 0;
  if (wait > 0) {
    paintTimer ??= setTimeout(() => {
      paintTimer = undefined;
      renderOutput();
    }, wait);
    return;
  }
  clearTimeout(paintTimer);
  paintTimer = undefined;
  paintedKey = key;
  lastPaint = performance.now();
  el.output.classList.toggle("placeholder", !state.engine);
  if (!state.engine) {
    el.output.textContent = NO_ENGINE;
  } else if (state.view === "markdown") {
    const pre = document.createElement("pre");
    pre.className = "raw";
    pre.textContent = state.output;
    el.output.replaceChildren(pre);
  } else {
    el.output.innerHTML = renderMarkdown(state.output);
  }
}

// ---- Actions ----

async function copy(button: HTMLButtonElement, formatted: boolean): Promise<void> {
  if (state.output === "" || !state.engine) return;
  const { markdown, html } = copyPayloads(state.output);
  try {
    await (formatted ? api.copyFormatted(html, markdown) : api.copyMarkdown(markdown));
    flashCopied(button);
  } catch (err) {
    console.error("copy failed:", err);
  }
}

// The original label is stored once, so a second copy within 1 s doesn't restore "Copied".
const copiedTimers = new Map<HTMLButtonElement, ReturnType<typeof setTimeout>>();
function flashCopied(button: HTMLButtonElement): void {
  button.dataset.label ??= button.textContent ?? "";
  clearTimeout(copiedTimers.get(button));
  button.textContent = "Copied";
  copiedTimers.set(button, setTimeout(() => (button.textContent = button.dataset.label ?? ""), 1000));
}

const settings = () =>
  openSettings({ onSaved: refreshEngines })
    .catch((err) => console.error("settings failed:", err))
    .finally(() => el.input.focus());

function onKey(e: KeyboardEvent): void {
  if (!e.ctrlKey || e.isComposing || isSettingsOpen()) return;
  const k = e.key.toLowerCase();
  const isC = k === "c" || e.code === "KeyC";
  const act = (f: () => void) => {
    e.preventDefault();
    f();
  };
  if (k === "enter") act(() => dispatch({ type: "translateNow" }));
  else if (e.shiftKey && !e.altKey && isC) act(() => void copy(el.copy, false));
  else if (e.altKey && !e.shiftKey && isC) act(() => void copy(el.copyFormatted, true));
  else if (e.shiftKey || e.altKey) return;
  else if (k === "l") act(() => dispatch({ type: "cycleSource" }));
  else if (k === "m") act(() => dispatch({ type: "toggleView" }));
  else if (k === "e") act(() => dispatch({ type: "cycleEngine" }));
  else if (k === ",") act(() => void settings());
}

function wire(): void {
  // `replacedAll` must be read before the edit: does the selection cover the whole non-empty value?
  let replacedAll = false;
  el.input.addEventListener("beforeinput", () => {
    const t = el.input;
    replacedAll = t.value !== "" && t.selectionStart === 0 && t.selectionEnd === t.value.length;
  });
  el.input.addEventListener("input", () => {
    dispatch({ type: "input", text: el.input.value, replacedAll });
    replacedAll = false;
  });
  el.target.addEventListener("change", () => dispatch({ type: "pickTarget", target: el.target.value }));
  el.engine.addEventListener("change", () => dispatch({ type: "pickEngine", engine: el.engine.value }));
  el.settings.addEventListener("click", () => void settings());
  el.viewRendered.addEventListener("click", () => state.view !== "rendered" && dispatch({ type: "toggleView" }));
  el.viewMarkdown.addEventListener("click", () => state.view !== "markdown" && dispatch({ type: "toggleView" }));
  el.copy.addEventListener("click", () => void copy(el.copy, false));
  el.copyFormatted.addEventListener("click", () => void copy(el.copyFormatted, true));
  // Middle-click (auxclick) too: otherwise the webview would open the link itself.
  const openLink = (e: MouseEvent) => {
    const a = (e.target as Element).closest("a[data-external]");
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href");
    if (href) api.openExternal(href).catch((err) => console.error("open link failed:", err));
  };
  el.output.addEventListener("click", openLink);
  el.output.addEventListener("auxclick", openLink);
  window.addEventListener("keydown", onKey);
}

const usable = (e: api.EngineInfo) => e.hasKey || !e.needsKey;

function initialEngine(s: api.Settings, engines: api.EngineInfo[]): string {
  const preferred = s.last_engine ?? s.default_engine;
  const ok = engines.filter(usable);
  return (ok.find((e) => e.id === preferred) ?? ok[0])?.id ?? "";
}

const option = (value: string, text: string, disabled = false) =>
  Object.assign(document.createElement("option"), { value, textContent: text, disabled });

function fillEngines(engines: api.EngineInfo[]): void {
  // replaceChildren resets the selection; render() (via the dispatch that follows) restores state.engine.
  el.engine.replaceChildren(...engines.map((e) => option(e.id, usable(e) ? e.name : `${e.name} (no key)`, !usable(e))));
}

// After settings or keys changed: reload engines and debounce, keep the current engine if still usable.
async function refreshEngines(): Promise<void> {
  const [settingsDto, engines] = await Promise.all([api.getSettings(), api.listEngines()]);
  debounceMs = settingsDto.debounce_ms;
  fillEngines(engines);
  const ok = engines.filter(usable).map((e) => e.id);
  dispatch({ type: "enginesChanged", engines: ok, engine: ok.includes(state.engine) ? state.engine : (ok[0] ?? "") });
}

async function start(): Promise<void> {
  wire();
  await api.onTranslation((seq, u) => dispatch({ type: "translation", seq, update: u }));
  const [settingsDto, languages, engines] = await Promise.all([api.getSettings(), api.listLanguages(), api.listEngines()]);
  langs = languages;
  debounceMs = settingsDto.debounce_ms;
  el.target.append(...langs.targets.map((t) => option(t.tag, t.name)));
  fillEngines(engines);
  state = initial(engines.filter(usable).map((e) => e.id), initialEngine(settingsDto, engines));
  // Text pasted while the calls above were in flight went into the state just replaced.
  if (el.input.value.trim() !== "") {
    dispatch({ type: "input", text: el.input.value, replacedAll: true });
    dispatch({ type: "translateNow" });
  }
  render();
  el.input.focus();
}

start().catch((err) => {
  console.error("startup failed:", err);
  el.output.textContent = `Startup failed: ${String(err)}`;
});
