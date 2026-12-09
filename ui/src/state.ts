export type SourceChoice = { kind: "auto" } | { kind: "lang"; lang: string };
export type Update = { kind: "chunk"; text: string } | { kind: "truncated" } | { kind: "notice"; text: string } | { kind: "done" } | { kind: "error"; message: string };
export interface State {
  text: string; seq: number;
  detection: { top: string | null; ranked: string[] } | null;
  source: SourceChoice | null; sourceManual: boolean;
  target: string | null; targetManual: boolean;
  engine: string; engines: string[];
  output: string; truncated: boolean; notices: string[]; error: string | null; busy: boolean;
  view: "rendered" | "markdown";
  autoCopy: boolean;
  /** The text came from the clipboard watcher: its translation is not auto-copied. */
  fromClipboard: boolean;
  /** The user copied (Ctrl+C in the output, a Copy button) while the request was in flight: no auto-copy for it. */
  manualCopy: boolean;
  lastOk: { text: string; source: string; target: string; engine: string } | null;
  /** `fromClipboard` is the request's own flag, kept when the user edits the text while it streams. */
  inFlight: { text: string; source: string; target: string; engine: string; fromClipboard: boolean } | null;
}
export type Event =
  | { type: "input"; text: string; replacedAll: boolean } | { type: "debounceFired" } | { type: "translateNow" }
  | { type: "detected"; detection: { top: string | null; ranked: string[] } } | { type: "resolved"; target: string; source: SourceChoice; text: string }
  | { type: "cycleSource" } | { type: "pickTarget"; target: string }
  | { type: "cycleEngine" } | { type: "pickEngine"; engine: string } | { type: "toggleView" }
  | { type: "translation"; seq: number; update: Update }
  | { type: "enginesChanged"; engines: string[]; engine: string }
  | { type: "clearInput" } | { type: "clipboardText"; text: string } | { type: "settingsChanged"; autoCopy: boolean } | { type: "manualCopy" };
export type Effect =
  | { type: "scheduleDebounce" } | { type: "cancelDebounce" } | { type: "detect"; text: string }
  | { type: "resolve"; source: SourceChoice; text: string }
  | { type: "translate"; seq: number; text: string; source: SourceChoice; target: string; engine: string }
  | { type: "cancel" } | { type: "saveLastEngine"; engine: string }
  | { type: "focusInput" } | { type: "copy"; markdown: string };

export function initial(engines: string[], engine: string, autoCopy = false): State {
  return {
    text: "", seq: 0, detection: null,
    source: null, sourceManual: false, target: null, targetManual: false,
    engine, engines,
    output: "", truncated: false, notices: [], error: null, busy: false,
    view: "rendered", autoCopy, fromClipboard: false, manualCopy: false, lastOk: null, inFlight: null,
  };
}

const isBlank = (t: string) => t.trim() === "";
const sourceKey = (c: SourceChoice | null) => (c && c.kind === "lang" ? c.lang : "auto");

type Request = NonNullable<State["lastOk"]>;
const sameRequest = (a: Request | null, b: Request) =>
  a !== null && a.text === b.text && a.source === b.source && a.target === b.target && a.engine === b.engine;

// Starts a translation unless the request equals the last successful one or the one in flight.
function translate(s: State): [State, Effect[]] {
  if (isBlank(s.text) || s.target === null) return [s, []];
  const source = s.source ?? { kind: "auto" as const };
  const req = { text: s.text, source: sourceKey(source), target: s.target, engine: s.engine };
  if (sameRequest(s.lastOk, req) || sameRequest(s.inFlight, req)) return [s, []];
  const flight = { ...req, fromClipboard: s.fromClipboard };
  const seq = s.seq + 1;
  return [
    { ...s, seq, busy: true, output: "", truncated: false, notices: [], error: null, manualCopy: false, lastOk: null, inFlight: flight },
    [{ type: "translate", seq, text: s.text, source, target: s.target, engine: s.engine }],
  ];
}

// After the source is known: resolve the target unless it was picked manually.
function afterSource(s: State): [State, Effect[]] {
  if (s.targetManual) return translate(s);
  return [s, [{ type: "resolve", source: s.source ?? { kind: "auto" }, text: s.text }]];
}

function startPipeline(s: State): [State, Effect[]] {
  if (isBlank(s.text)) return [s, []];
  if (s.sourceManual) return afterSource(s);
  return [s, [{ type: "detect", text: s.text }]];
}

// Blank input or Ctrl+L: back to the empty state; bumping seq makes late updates stale.
function clear(s: State, text: string): [State, Effect[]] {
  return [
    {
      ...s, text, seq: s.seq + 1, detection: null, source: null, target: null,
      sourceManual: false, targetManual: false,
      output: "", truncated: false, notices: [], error: null, busy: false, lastOk: null, inFlight: null,
    },
    [{ type: "cancel" }, { type: "cancelDebounce" }],
  ];
}

export function update(s: State, e: Event): [State, Effect[]] {
  switch (e.type) {
    case "input": {
      if (isBlank(e.text)) return clear(s, e.text);
      const reset = e.replacedAll ? { sourceManual: false, targetManual: false } : {};
      return [{ ...s, ...reset, text: e.text, fromClipboard: false }, [{ type: "scheduleDebounce" }]];
    }
    case "clearInput": {
      const [n, fx] = clear(s, "");
      return [{ ...n, fromClipboard: false }, [...fx, { type: "focusInput" }]];
    }
    case "clipboardText": {
      if (isBlank(e.text)) return [s, []];
      // No debounce: the text is complete the moment it is copied.
      const [n, fx] = startPipeline({ ...s, text: e.text, sourceManual: false, targetManual: false, fromClipboard: true });
      return [n, [{ type: "cancelDebounce" }, ...fx]];
    }
    case "settingsChanged":
      return [{ ...s, autoCopy: e.autoCopy }, []];
    case "manualCopy":
      return s.inFlight ? [{ ...s, manualCopy: true }, []] : [s, []];
    case "debounceFired":
      return startPipeline(s);
    case "translateNow": {
      const [n, fx] = startPipeline(s);
      return [n, [{ type: "cancelDebounce" }, ...fx]];
    }
    case "detected": {
      if (isBlank(s.text)) return [s, []];
      const n: State = { ...s, detection: e.detection };
      if (!s.sourceManual) n.source = e.detection.top ? { kind: "lang", lang: e.detection.top } : { kind: "auto" };
      return afterSource(n);
    }
    case "resolved": {
      // A result for older text or another source is stale; the newer request resolves again.
      if (isBlank(s.text) || s.targetManual || e.text !== s.text || sourceKey(e.source) !== sourceKey(s.source)) return [s, []];
      return translate({ ...s, target: e.target });
    }
    case "cycleSource": {
      const ranked = s.detection?.ranked ?? [];
      if (ranked.length === 0) return [s, []];
      const cur = s.source && s.source.kind === "lang" ? ranked.indexOf(s.source.lang) : -1;
      const next = ranked[(cur + 1) % ranked.length];
      return afterSource({ ...s, source: { kind: "lang", lang: next }, sourceManual: true });
    }
    case "pickTarget":
      return translate({ ...s, target: e.target, targetManual: true });
    case "cycleEngine": {
      if (s.engines.length === 0) return [s, []];
      const next = s.engines[(s.engines.indexOf(s.engine) + 1) % s.engines.length];
      return pickEngine(s, next);
    }
    case "pickEngine":
      return s.engines.includes(e.engine) ? pickEngine(s, e.engine) : [s, []];
    case "enginesChanged": {
      // Model or base URL may have changed, so the last result no longer blocks a re-run.
      const n = { ...s, engines: e.engines, lastOk: null };
      if (e.engine === s.engine) return [n, []];
      if (e.engine === "") {
        return [{ ...n, engine: "", seq: s.seq + 1, busy: false, output: "", error: null, lastOk: null, inFlight: null }, [{ type: "cancel" }]];
      }
      return switchEngine(n, e.engine);
    }
    case "toggleView":
      return [{ ...s, view: s.view === "rendered" ? "markdown" : "rendered" }, []];
    case "translation": {
      if (e.seq !== s.seq) return [s, []];
      const u = e.update;
      switch (u.kind) {
        case "chunk": return [{ ...s, output: s.output + u.text }, []];
        case "truncated": return [{ ...s, truncated: true }, []];
        case "notice": return [{ ...s, notices: [...s.notices, u.text] }, []];
        case "done": {
          const { fromClipboard, ...req } = s.inFlight ?? { fromClipboard: false };
          const n = { ...s, busy: false, lastOk: s.inFlight ? (req as Request) : null, inFlight: null };
          return [n, s.autoCopy && !fromClipboard && !s.manualCopy && s.output !== "" ? [{ type: "copy", markdown: s.output }] : []];
        }
        case "error": return [{ ...s, busy: false, error: u.message, lastOk: null, inFlight: null }, []];
      }
    }
  }
}

// Ctrl+E / dropdown: switch now, translate after the debounce so passing an engine costs nothing.
function pickEngine(s: State, engine: string): [State, Effect[]] {
  const fx: Effect[] = [{ type: "saveLastEngine", engine }];
  if (!isBlank(s.text)) fx.push({ type: "scheduleDebounce" });
  return [{ ...s, engine }, fx];
}

function switchEngine(s: State, engine: string): [State, Effect[]] {
  const [n, fx] = translate({ ...s, engine });
  return [n, [{ type: "saveLastEngine", engine }, ...fx]];
}

export function statusText(s: State, names: { lang(code: string): string; target(tag: string): string }): string {
  if (isBlank(s.text) || s.target === null) return "";
  const target = names.target(s.target);
  if (s.sourceManual && s.source && s.source.kind === "lang") return `${names.lang(s.source.lang)} (manual) → ${target}`;
  const top = s.detection?.top;
  if (top) return `Detected: ${names.lang(top)} → ${target}`;
  return `Language not recognized → ${target}`;
}
