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
  lastOk: { text: string; source: string; target: string; engine: string } | null;
  inFlight: { text: string; source: string; target: string; engine: string } | null;
}
export type Event =
  | { type: "input"; text: string; replacedAll: boolean } | { type: "debounceFired" } | { type: "translateNow" }
  | { type: "detected"; detection: { top: string | null; ranked: string[] } } | { type: "resolved"; target: string }
  | { type: "cycleSource" } | { type: "pickTarget"; target: string }
  | { type: "cycleEngine" } | { type: "pickEngine"; engine: string } | { type: "toggleView" }
  | { type: "translation"; seq: number; update: Update }
  | { type: "enginesChanged"; engines: string[]; engine: string };
export type Effect =
  | { type: "scheduleDebounce" } | { type: "cancelDebounce" } | { type: "detect"; text: string }
  | { type: "resolve"; source: SourceChoice }
  | { type: "translate"; seq: number; text: string; source: SourceChoice; target: string; engine: string }
  | { type: "cancel" } | { type: "saveLastEngine"; engine: string };

export function initial(engines: string[], engine: string): State {
  return {
    text: "", seq: 0, detection: null,
    source: null, sourceManual: false, target: null, targetManual: false,
    engine, engines,
    output: "", truncated: false, notices: [], error: null, busy: false,
    view: "rendered", lastOk: null, inFlight: null,
  };
}

const isBlank = (t: string) => t.trim() === "";
const sourceKey = (c: SourceChoice | null) => (c && c.kind === "lang" ? c.lang : "auto");

// Starts a translation unless the request equals the last successful one.
function translate(s: State): [State, Effect[]] {
  if (isBlank(s.text) || s.target === null) return [s, []];
  const source = s.source ?? { kind: "auto" as const };
  const req = { text: s.text, source: sourceKey(source), target: s.target, engine: s.engine };
  const l = s.lastOk;
  if (l && l.text === req.text && l.source === req.source && l.target === req.target && l.engine === req.engine) {
    return [s, []];
  }
  const seq = s.seq + 1;
  return [
    { ...s, seq, busy: true, output: "", truncated: false, notices: [], error: null, lastOk: null, inFlight: req },
    [{ type: "translate", seq, text: s.text, source, target: s.target, engine: s.engine }],
  ];
}

// After the source is known: resolve the target unless it was picked manually.
function afterSource(s: State): [State, Effect[]] {
  if (s.targetManual) return translate(s);
  return [s, [{ type: "resolve", source: s.source ?? { kind: "auto" } }]];
}

function startPipeline(s: State): [State, Effect[]] {
  if (isBlank(s.text)) return [s, []];
  if (s.sourceManual) return afterSource(s);
  return [s, [{ type: "detect", text: s.text }]];
}

export function update(s: State, e: Event): [State, Effect[]] {
  switch (e.type) {
    case "input": {
      if (isBlank(e.text)) {
        return [
          {
            ...s, text: e.text, seq: s.seq + 1, detection: null, source: null, target: null,
            sourceManual: false, targetManual: false,
            output: "", truncated: false, notices: [], error: null, busy: false, lastOk: null, inFlight: null,
          },
          [{ type: "cancel" }, { type: "cancelDebounce" }],
        ];
      }
      const reset = e.replacedAll ? { sourceManual: false, targetManual: false } : {};
      return [{ ...s, ...reset, text: e.text }, [{ type: "scheduleDebounce" }]];
    }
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
      if (isBlank(s.text) || s.targetManual) return [s, []];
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
      return switchEngine(s, next);
    }
    case "pickEngine":
      return s.engines.includes(e.engine) ? switchEngine(s, e.engine) : [s, []];
    case "enginesChanged": {
      const n = { ...s, engines: e.engines };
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
        case "done":
          return [{
            ...s, busy: false, lastOk: s.inFlight, inFlight: null,
          }, []];
        case "error": return [{ ...s, busy: false, error: u.message, lastOk: null, inFlight: null }, []];
      }
    }
  }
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
