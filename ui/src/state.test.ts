import { afterEach, describe, expect, it } from "vitest";
import { setLanguage } from "./i18n";
import { initial, noEngineText, statusText, update, type Effect, type Event, type SourceChoice, type State } from "./state";

const names = {
  lang: (c: string) => ({ en: "English", zh: "Chinese" })[c] ?? c,
  target: (t: string) => ({ "zh-Hans": "Chinese (Simplified)", "en-US": "English (US)" })[t] ?? t,
};
const det = (top: string | null, ranked: string[] = top ? [top] : []) => ({ top, ranked });

function run(s: State, ...evs: Event[]): [State, Effect[]] {
  let fx: Effect[] = [];
  for (const e of evs) [s, fx] = update(s, e);
  return [s, fx];
}
const types = (fx: Effect[]) => fx.map((f) => f.type);
const base = () => initial(["claude", "google", "deepl"], "claude");
const input = (text: string, replacedAll = false): Event => ({ type: "input", text, replacedAll });
const EN: SourceChoice = { kind: "lang", lang: "en" };
const ZH: SourceChoice = { kind: "lang", lang: "zh" };
/** The resolve result for `text` with `source` (default: "hello", English). */
const resolved = (target: string, text = "hello", source: SourceChoice = EN): Event => ({ type: "resolved", target, source, text });

/** Drive to a state where a translation of "hello" (en -> zh-Hans) is in flight. */
function inFlight(): State {
  return run(base(), input("hello"), { type: "debounceFired" },
    { type: "detected", detection: det("en", ["en", "zh"]) }, resolved("zh-Hans"))[0];
}
const finished = (s: State) => run(s, { type: "translation", seq: s.seq, update: { kind: "done" } })[0];

/** A state with a translation of "hello" in flight and the auto-copy setting as given. */
function initialAuto(autoCopy: boolean): State {
  return { ...inFlight(), autoCopy };
}

describe("state", () => {
  it("initial state", () => {
    const s = base();
    expect(s).toMatchObject({ text: "", seq: 0, busy: false, view: "rendered", engine: "claude", lastOk: null });
  });

  it("input schedules debounce", () => {
    const [s, fx] = update(base(), input("hi"));
    expect(s.text).toBe("hi");
    expect(fx).toEqual([{ type: "scheduleDebounce" }]);
  });

  it("blank_input_clears_and_cancels", () => {
    let s = inFlight();
    s = run(s, { type: "translation", seq: s.seq, update: { kind: "chunk", text: "x" } },
      { type: "translation", seq: s.seq, update: { kind: "notice", text: "n" } })[0];
    const [n, fx] = update(s, input("  \n"));
    expect(n).toMatchObject({ output: "", notices: [], error: null, busy: false, truncated: false });
    expect(types(fx)).toEqual(["cancel", "cancelDebounce"]);
  });

  it("blank_does_not_mutate_input_state", () => {
    const s = inFlight();
    const copy = structuredClone(s);
    update(s, input(""));
    expect(s).toEqual(copy);
  });

  it("debounce_fired_detects", () => {
    const [, fx] = run(base(), input("hello"), { type: "debounceFired" });
    expect(fx).toEqual([{ type: "detect", text: "hello" }]);
  });

  it("debounce_on_blank_is_noop", () => {
    expect(update(base(), { type: "debounceFired" })[1]).toEqual([]);
  });

  it("translate_now_cancels_debounce_and_detects", () => {
    const [, fx] = run(base(), input("hello"), { type: "translateNow" });
    expect(fx).toEqual([{ type: "cancelDebounce" }, { type: "detect", text: "hello" }]);
  });

  it("detected_sets_source_and_resolves", () => {
    const [s, fx] = run(base(), input("hello"), { type: "debounceFired" }, { type: "detected", detection: det("en", ["en", "zh"]) });
    expect(s.source).toEqual({ kind: "lang", lang: "en" });
    expect(fx).toEqual([{ type: "resolve", source: { kind: "lang", lang: "en" }, text: "hello" }]);
  });

  it("detected_null_top_means_auto", () => {
    const [s, fx] = run(base(), input("???"), { type: "detected", detection: det(null) });
    expect(s.source).toEqual({ kind: "auto" });
    expect(fx).toEqual([{ type: "resolve", source: { kind: "auto" }, text: "???" }]);
  });

  it("resolved_translates_with_incremented_seq", () => {
    const s0 = run(base(), input("hello"), { type: "detected", detection: det("en") })[0];
    const [s, fx] = update(s0, resolved("zh-Hans"));
    expect(s).toMatchObject({ seq: 1, busy: true, target: "zh-Hans", output: "" });
    expect(fx).toEqual([{ type: "translate", seq: 1, text: "hello", source: { kind: "lang", lang: "en" }, target: "zh-Hans", engine: "claude" }]);
  });

  it("starting_translate_clears_previous_result", () => {
    let s = inFlight();
    s = run(s, { type: "translation", seq: s.seq, update: { kind: "chunk", text: "你好" } },
      { type: "translation", seq: s.seq, update: { kind: "truncated" } },
      { type: "translation", seq: s.seq, update: { kind: "error", message: "boom" } })[0];
    const [n] = update(s, { type: "pickTarget", target: "en-US" });
    expect(n).toMatchObject({ output: "", truncated: false, notices: [], error: null, busy: true, seq: s.seq + 1 });
  });

  it("source_manual_skips_detect", () => {
    const s = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) }, { type: "cycleSource" })[0];
    const [, fx] = update(s, { type: "debounceFired" });
    expect(fx).toEqual([{ type: "resolve", source: { kind: "lang", lang: "zh" }, text: "hello" }]);
  });

  it("both_manual_goes_straight_to_translate", () => {
    const s = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) },
      { type: "cycleSource" }, { type: "pickTarget", target: "en-US" },
      { type: "translation", seq: 1, update: { kind: "error", message: "x" } })[0];
    const [, fx] = update(s, { type: "translateNow" });
    expect(types(fx)).toEqual(["cancelDebounce", "translate"]);
  });

  it("target_manual_skips_resolve_after_detect", () => {
    const s0 = run(base(), input("hello"), { type: "pickTarget", target: "en-US" }, { type: "translation", seq: 1, update: { kind: "done" } })[0];
    const [, fx] = update({ ...s0, lastOk: null }, { type: "detected", detection: det("en") });
    expect(types(fx)).toEqual(["translate"]);
  });

  it("cycle_from_auto_starts_at_ranked_0", () => {
    const s0 = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) })[0];
    expect(s0.source).toEqual({ kind: "lang", lang: "en" });
    const auto = { ...s0, source: { kind: "auto" } as const };
    const [s, fx] = update(auto, { type: "cycleSource" });
    expect(s.source).toEqual({ kind: "lang", lang: "en" });
    expect(s.sourceManual).toBe(true);
    expect(fx).toEqual([{ type: "resolve", source: { kind: "lang", lang: "en" }, text: "hello" }]);
  });

  it("cycle_source_advances_and_wraps", () => {
    let s = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) })[0];
    s = update(s, { type: "cycleSource" })[0];
    expect(s.source).toEqual({ kind: "lang", lang: "zh" });
    s = update(s, { type: "cycleSource" })[0];
    expect(s.source).toEqual({ kind: "lang", lang: "en" });
  });

  it("cycle_source_without_ranked_is_noop", () => {
    const s = run(base(), input("hello"))[0];
    expect(update(s, { type: "cycleSource" })).toEqual([s, []]);
  });

  it("pick_target_sets_manual_and_translates", () => {
    const [s, fx] = run(base(), input("hello"), { type: "pickTarget", target: "en-GB" });
    expect(s).toMatchObject({ target: "en-GB", targetManual: true });
    expect(types(fx)).toEqual(["translate"]);
  });

  it("manual_override_survives_edits_but_not_replace_all", () => {
    let s = run(base(), input("hello"), { type: "pickTarget", target: "en-GB" }, { type: "cycleSource" })[0];
    s = update(s, input("hello world"))[0];
    expect(s.targetManual).toBe(true);
    s = update({ ...s, sourceManual: true }, input("hello there"))[0];
    expect(s.sourceManual).toBe(true);
    s = update(s, input("replaced", true))[0];
    expect(s).toMatchObject({ sourceManual: false, targetManual: false });
  });

  it("blank_resets_manual_flags", () => {
    const s0 = run(base(), input("hello"), { type: "pickTarget", target: "en-GB" })[0];
    expect(update(s0, input(""))[0]).toMatchObject({ sourceManual: false, targetManual: false });
  });

  it("stale_updates_ignored", () => {
    const s = inFlight();
    const [n, fx] = update(s, { type: "translation", seq: s.seq - 1, update: { kind: "chunk", text: "old" } });
    expect(n).toEqual(s);
    expect(fx).toEqual([]);
  });

  it("chunks_append_and_flags_recorded", () => {
    let s = inFlight();
    s = run(s, { type: "translation", seq: s.seq, update: { kind: "chunk", text: "你" } },
      { type: "translation", seq: s.seq, update: { kind: "chunk", text: "好" } },
      { type: "translation", seq: s.seq, update: { kind: "truncated" } },
      { type: "translation", seq: s.seq, update: { kind: "notice", text: "careful" } })[0];
    expect(s).toMatchObject({ output: "你好", truncated: true, notices: ["careful"], busy: true });
  });

  it("done_sets_last_ok_and_not_busy", () => {
    const s = finished(inFlight());
    expect(s.busy).toBe(false);
    expect(s.lastOk).toEqual({ text: "hello", source: "en", target: "zh-Hans", engine: "claude" });
  });

  it("done_after_edit_does_not_stamp_new_text_as_last_ok", () => {
    const s0 = inFlight();
    const [s1] = run(s0, input("hello world"), { type: "translation", seq: s0.seq, update: { kind: "done" } });
    expect(s1.lastOk).toEqual({ text: "hello", source: "en", target: "zh-Hans", engine: "claude" });
    const [, fx] = run(s1, { type: "debounceFired" }, { type: "detected", detection: det("en", ["en", "zh"]) },
      resolved("zh-Hans", "hello world"));
    expect(fx).toMatchObject([{ type: "translate", text: "hello world" }]);
  });

  it("done_after_cycle_source_does_not_stamp_new_source_as_last_ok", () => {
    const s0 = inFlight();
    const [s1, fx1] = run(s0, { type: "cycleSource" }, { type: "translation", seq: s0.seq, update: { kind: "done" } });
    expect(fx1).toEqual([]);
    expect(s1.lastOk).toEqual({ text: "hello", source: "en", target: "zh-Hans", engine: "claude" });
    const [, fx] = update(s1, resolved("zh-Hans", "hello", ZH));
    expect(fx).toMatchObject([{ type: "translate", source: { kind: "lang", lang: "zh" } }]);
  });

  it("error_after_chunks_keeps_partial_output", () => {
    let s = inFlight();
    s = run(s, { type: "translation", seq: s.seq, update: { kind: "chunk", text: "你" } },
      { type: "translation", seq: s.seq, update: { kind: "error", message: "boom" } })[0];
    expect(s).toMatchObject({ output: "你", error: "boom", busy: false });
  });

  it("identical_request_not_resent", () => {
    const s = finished(inFlight());
    const [n, fx] = update(s, { type: "translateNow" });
    expect(fx.some((f) => f.type === "translate")).toBe(false);
    const [, fx2] = run(n, { type: "detected", detection: det("en") }, resolved("zh-Hans"));
    expect(fx2).toEqual([]);
  });

  it("stale_resolved_for_older_text_is_ignored", () => {
    const s0 = run(base(), input("hello"), { type: "debounceFired" }, { type: "detected", detection: det("en") })[0];
    const s1 = update(s0, input("hello world"))[0];
    const [n, fx] = update(s1, resolved("zh-Hans", "hello"));
    expect(n).toEqual(s1);
    expect(fx).toEqual([]);
  });

  it("stale_resolved_for_older_source_is_ignored", () => {
    const s0 = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) }, { type: "cycleSource" })[0];
    const [n, fx] = update(s0, resolved("zh-Hans", "hello", EN));
    expect(n).toEqual(s0);
    expect(fx).toEqual([]);
    expect(types(update(s0, resolved("en-US", "hello", ZH))[1])).toEqual(["translate"]);
  });

  it("in_flight_request_not_resent", () => {
    const s = inFlight();
    const [n, fx] = run(s, { type: "translateNow" }, { type: "detected", detection: det("en", ["en", "zh"]) }, resolved("zh-Hans"));
    expect(fx).toEqual([]);
    expect(n).toMatchObject({ seq: s.seq, busy: true, inFlight: s.inFlight });
  });

  it("identical_after_error_is_resent", () => {
    let s = finished(inFlight());
    s = update(s, { type: "pickTarget", target: "en-US" })[0];
    s = update(s, { type: "translation", seq: s.seq, update: { kind: "error", message: "x" } })[0];
    const [, fx] = update(s, { type: "pickTarget", target: "en-US" });
    expect(types(fx)).toEqual(["translate"]);
  });

  it("changed_engine_is_resent_after_debounce", () => {
    const [s, fx] = update(finished(inFlight()), { type: "pickEngine", engine: "google" });
    expect(s.engine).toBe("google");
    expect(fx).toEqual([{ type: "saveLastEngine", engine: "google" }, { type: "scheduleDebounce" }]);
    const [, fx2] = run(s, { type: "debounceFired" }, { type: "detected", detection: det("en") }, resolved("zh-Hans"));
    expect(fx2).toMatchObject([{ type: "translate", engine: "google" }]);
  });

  it("pick_engine_on_blank_input_only_saves", () => {
    const [s, fx] = update(base(), { type: "pickEngine", engine: "deepl" });
    expect(s.engine).toBe("deepl");
    expect(fx).toEqual([{ type: "saveLastEngine", engine: "deepl" }]);
  });

  it("cycle_engine_wraps_saves_and_debounces", () => {
    let s = finished(inFlight());
    let fx: Effect[];
    [s, fx] = update(s, { type: "cycleEngine" });
    expect(s.engine).toBe("google");
    expect(fx).toEqual([{ type: "saveLastEngine", engine: "google" }, { type: "scheduleDebounce" }]);
    s = update(s, { type: "cycleEngine" })[0];
    s = update(s, { type: "cycleEngine" })[0];
    expect(s.engine).toBe("claude");
  });

  it("cycle_engine_with_no_engines_is_noop", () => {
    const s = initial([], "");
    expect(update(s, { type: "cycleEngine" })).toEqual([s, []]);
  });

  it("toggle_view", () => {
    const s = update(base(), { type: "toggleView" })[0];
    expect(s.view).toBe("markdown");
    expect(update(s, { type: "toggleView" })[0].view).toBe("rendered");
  });

  it("update_does_not_mutate_input", () => {
    const s = inFlight();
    const copy = structuredClone(s);
    update(s, { type: "translation", seq: s.seq, update: { kind: "chunk", text: "x" } });
    update(s, { type: "cycleEngine" });
    expect(s).toEqual(copy);
  });

  it("status_text", () => {
    const detected = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) }, resolved("zh-Hans"))[0];
    expect(statusText(detected, names)).toBe("Detected: English → Chinese (Simplified)");
    const manual = run(detected, { type: "cycleSource" }, resolved("en-US", "hello", ZH))[0];
    expect(statusText(manual, names)).toBe("Chinese (manual) → English (US)");
    const unknown = run(base(), input("???"), { type: "detected", detection: det(null) }, resolved("en-US", "???", { kind: "auto" }))[0];
    expect(statusText(unknown, names)).toBe("Language not recognized → English (US)");
    expect(statusText(base(), names)).toBe("");
  });

  it("enginesChanged keeps the engine and output but lets Ctrl+Enter re-run", () => {
    const s = run(finished(inFlight()), { type: "translation", seq: 1, update: { kind: "chunk", text: "x" } })[0];
    const [n, fx] = update(s, { type: "enginesChanged", engines: ["claude", "deepl"], engine: "claude" });
    expect(n.engines).toEqual(["claude", "deepl"]);
    expect(n.engine).toBe("claude");
    expect(n.output).toBe(s.output);
    // Model or base URL may have changed: the same request is no longer "already done".
    expect(n.lastOk).toBeNull();
    expect(fx).toEqual([]);
    const [, fx2] = run(n, { type: "translateNow" }, { type: "detected", detection: det("en") }, resolved("zh-Hans"));
    expect(types(fx2)).toEqual(["translate"]);
  });

  it("enginesChanged switches to the new engine, saves it and retranslates", () => {
    const s = finished(inFlight());
    const [n, fx] = update(s, { type: "enginesChanged", engines: ["google"], engine: "google" });
    expect(n.engine).toBe("google");
    expect(types(fx)).toEqual(["saveLastEngine", "translate"]);
  });

  it("enginesChanged with no usable engine clears the engine and cancels", () => {
    const [n, fx] = update(inFlight(), { type: "enginesChanged", engines: [], engine: "" });
    expect(n).toMatchObject({ engine: "", engines: [], busy: false });
    expect(types(fx)).toEqual(["cancel"]);
  });
  // ---- Ctrl+L / Ctrl+D / auto-copy ----
  const chunk = (s: State, text: string): Event => ({ type: "translation", seq: s.seq, update: { kind: "chunk", text } });
  const done = (s: State): Event => ({ type: "translation", seq: s.seq, update: { kind: "done" } });

  it("ctrl_l_clears_and_focuses", () => {
    let s = inFlight();
    s = run(s, chunk(s, "x"), { type: "translation", seq: s.seq, update: { kind: "notice", text: "n" } }, { type: "cycleSource" }, { type: "pickTarget", target: "en-US" })[0];
    const [n, fx] = update(s, { type: "clearInput" });
    expect(n).toMatchObject({
      text: "", output: "", notices: [], error: null, busy: false, truncated: false, detection: null, source: null, target: null,
      sourceManual: false, targetManual: false, lastOk: null, inFlight: null, seq: s.seq + 1,
    });
    expect(types(fx)).toEqual(["cancel", "cancelDebounce", "focusInput"]);
  });

  it("ctrl_l_while_streaming_cancels_and_ignores_late_chunks", () => {
    let s = inFlight();
    const old = s.seq;
    s = run(s, chunk(s, "par"), { type: "clearInput" })[0];
    const [n, fx] = update(s, { type: "translation", seq: old, update: { kind: "chunk", text: "late" } });
    expect(n.output).toBe("");
    expect(fx).toEqual([]);
    expect(update(s, { type: "translation", seq: old, update: { kind: "done" } })).toEqual([s, []]);
  });

  it("ctrl_d_switches_source", () => {
    const s = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) })[0];
    const [n] = update(s, { type: "cycleSource" });
    expect(n).toMatchObject({ source: ZH, sourceManual: true });
  });

  it("auto_copy_on_done_only_for_current_seq_and_nonempty", () => {
    const s0 = initialAuto(true);
    const old = s0.seq;
    let s = run(s0, chunk(s0, "hola"))[0];
    // A stale done does nothing.
    expect(update(s, { type: "translation", seq: old - 1, update: { kind: "done" } })[1]).toEqual([]);
    expect(update(s, done(s))[1]).toEqual([{ type: "copy", markdown: "hola" }]);
    // Empty output: nothing to copy.
    expect(update(s0, done(s0))[1]).toEqual([]);
  });

  it("no_auto_copy_on_error", () => {
    const s0 = initialAuto(true);
    const s = run(s0, chunk(s0, "partial"))[0];
    expect(update(s, { type: "translation", seq: s.seq, update: { kind: "error", message: "x" } })[1]).toEqual([]);
  });

  it("a manual copy while the request is in flight skips its auto-copy; the next request copies again", () => {
    const s0 = initialAuto(true);
    const s = run(s0, chunk(s0, "hola"), { type: "manualCopy" })[0];
    expect(s.manualCopy).toBe(true);
    expect(update(s, done(s))[1]).toEqual([]);
    // A new request starts without the mark.
    const next = run(finished(s), input("hello again"), { type: "debounceFired" },
      { type: "detected", detection: det("en") }, resolved("zh-Hans", "hello again"))[0];
    expect(next.inFlight).not.toBeNull();
    expect(next.manualCopy).toBe(false);
    const n = run(next, chunk(next, "otra"))[0];
    expect(update(n, done(n))[1]).toEqual([{ type: "copy", markdown: "otra" }]);
  });

  it("a manual copy with nothing in flight changes nothing", () => {
    const s = finished(initialAuto(true));
    expect(update(s, { type: "manualCopy" })).toEqual([s, []]);
  });

  it("auto_copy_off_respected", () => {
    const s0 = initialAuto(false);
    const s = run(s0, chunk(s0, "hola"))[0];
    expect(update(s, done(s))[1]).toEqual([]);
    const on = run(s, { type: "settingsChanged", autoCopy: true })[0];
    expect(update(on, done(on))[1]).toEqual([{ type: "copy", markdown: "hola" }]);
  });

  describe("clipboardText", () => {
    const clip = (text: string): Event => ({ type: "clipboardText", text });

    it("starts the pipeline at once, with no debounce", () => {
      const [s, fx] = update(base(), clip("hello there"));
      expect(s).toMatchObject({ text: "hello there", fromClipboard: true, sourceManual: false, targetManual: false });
      expect(types(fx)).toEqual(["cancelDebounce", "detect"]);
      expect(types(fx)).not.toContain("scheduleDebounce");
    });

    it("resets manual source and target picks", () => {
      const s0 = { ...base(), sourceManual: true, targetManual: true };
      const [s] = update(s0, clip("hello"));
      expect(s).toMatchObject({ sourceManual: false, targetManual: false });
    });

    it("a blank text changes nothing", () => {
      const s = base();
      const [n, fx] = update(s, clip("  \n "));
      expect(n).toEqual(s);
      expect(fx).toEqual([]);
    });

    it("its translation is not auto-copied, but a later typed one is", () => {
      let s = run({ ...base(), autoCopy: true }, clip("hello"), { type: "detected", detection: det("en", ["en"]) }, resolved("zh-Hans"))[0];
      expect(s.fromClipboard).toBe(true);
      s = run(s, chunk(s, "hola"))[0];
      expect(update(s, done(s))[1]).toEqual([]);
      s = run(finished(s), input("hello again"), { type: "debounceFired" }, { type: "detected", detection: det("en", ["en"]) }, resolved("zh-Hans", "hello again"))[0];
      expect(s.fromClipboard).toBe(false);
      s = run(s, chunk(s, "hola"))[0];
      expect(update(s, done(s))[1]).toEqual([{ type: "copy", markdown: "hola" }]);
    });

    it("a typed edit while the clipboard translation streams does not make it auto-copied", () => {
      let s = run({ ...base(), autoCopy: true }, clip("hello"), { type: "detected", detection: det("en", ["en"]) }, resolved("zh-Hans"))[0];
      s = run(s, chunk(s, "ho"))[0];
      // Typing before the debounce fires: the same request is still in flight.
      s = run(s, input("hello!"))[0];
      expect(s.fromClipboard).toBe(false);
      s = run(s, chunk(s, "la"))[0];
      expect(update(s, done(s))[1]).toEqual([]);
    });

    it("clearInput also clears the flag", () => {
      const s = run(base(), clip("hello"), { type: "clearInput" })[0];
      expect(s.fromClipboard).toBe(false);
    });
  });

  describe("history saving", () => {
    const chunk = (s: State, text: string): Event => ({ type: "translation", seq: s.seq, update: { kind: "chunk", text } });
    const done = (s: State): Event => ({ type: "translation", seq: s.seq, update: { kind: "done" } });
    const saves = (fx: Effect[]) => fx.filter((f) => f.type === "saveHistory");
    const go = (save: boolean, text = "Hello"): [State, Effect[]] =>
      run(base(), input(text), { type: "translateNow", save },
        { type: "detected", detection: det("en") }, resolved("zh-Hans", text));
    const finishReq = (s: State, out = "你好"): [State, Effect[]] => run(s, chunk(s, out), done(s));
    const entry = { source_text: "Hello", output: "你好", source: "en", target: "zh-Hans", engine: "claude", from_picture: false };

    it("ctrl_enter_saves_when_the_translation_finishes", () => {
      const [s] = go(true);
      const [, fx] = finishReq(s);
      expect(saves(fx)).toEqual([{ type: "saveHistory", entry }]);
    });

    it("plain_translate_now_and_debounce_do_not_save", () => {
      const [s] = go(false);
      expect(saves(finishReq(s)[1])).toEqual([]);
      const d = run(base(), input("Hello"), { type: "debounceFired" },
        { type: "detected", detection: det("en") }, resolved("zh-Hans", "Hello"))[0];
      expect(saves(finishReq(d)[1])).toEqual([]);
    });

    it("ctrl_enter_on_a_finished_result_saves_at_once", () => {
      const [s] = finishReq(go(true)[0]);
      const [, fx] = run(s, { type: "translateNow", save: true }, { type: "detected", detection: det("en") }, resolved("zh-Hans", "Hello"));
      expect(saves(fx)).toEqual([{ type: "saveHistory", entry }]);
      expect(types(fx)).not.toContain("translate");
    });

    it("ctrl_enter_twice_while_in_flight_saves_once", () => {
      const [s0] = go(true);
      const [s1, fx1] = run(s0, { type: "translateNow", save: true }, { type: "detected", detection: det("en") }, resolved("zh-Hans", "Hello"));
      let all = [...fx1];
      const [, fx2] = finishReq(s1);
      all = [...all, ...fx2];
      expect(saves(all)).toHaveLength(1);
    });

    it("edited_during_flight_saves_the_requests_text", () => {
      const [s0] = go(true);
      const s1 = update(s0, input("Hello world"))[0];
      const [, fx] = finishReq(s1);
      const saved = saves(fx);
      expect(saved).toHaveLength(1);
      expect((saved[0] as Extract<Effect, { type: "saveHistory" }>).entry.source_text).toBe("Hello");
    });

    it("error_saves_nothing", () => {
      const [s0] = go(true);
      const [s1, fx1] = run(s0, { type: "translation", seq: s0.seq, update: { kind: "error", message: "x" } });
      expect(saves(fx1)).toEqual([]);
      const [, fx2] = finishReq(run(s1, { type: "translateNow" }, { type: "detected", detection: det("en") }, resolved("zh-Hans", "Hello"))[0]);
      expect(saves(fx2)).toEqual([]);
    });

    it("clipboard_translation_does_not_save", () => {
      const s = run(base(), { type: "clipboardText", text: "Hello" }, { type: "detected", detection: det("en") }, resolved("zh-Hans", "Hello"))[0];
      expect(saves(finishReq(s)[1])).toEqual([]);
    });

    const restoreEv = (source = "en"): Event => ({ type: "restore", entry: { source_text: "Hello", output: "你好", source, target: "zh-Hans" } });

    it("restore_shows_entry_without_translating", () => {
      const busy = inFlight();
      const [s, fx] = update(busy, restoreEv());
      expect(s).toMatchObject({
        text: "Hello", output: "你好", busy: false, error: null, seq: busy.seq + 1, target: "zh-Hans",
        source: { kind: "lang", lang: "en" }, inFlight: null,
        lastOk: { text: "Hello", source: "en", target: "zh-Hans", engine: busy.engine },
      });
      expect(s.detection?.top).toBe("en");
      expect(types(fx)).toEqual(expect.arrayContaining(["cancel", "cancelDebounce"]));
      expect(types(fx)).not.toContain("translate");
      expect(types(fx)).not.toContain("detect");
      const [late, lfx] = update(s, { type: "translation", seq: busy.seq, update: { kind: "chunk", text: "x" } });
      expect(late.output).toBe("你好");
      expect(lfx).toEqual([]);
      const auto = update(busy, restoreEv("auto"))[0];
      expect(auto.source).toEqual({ kind: "auto" });
      expect(auto.detection?.top).toBeNull();
    });

    const restoreOf = (source: string, target: string): Event =>
      ({ type: "restore", entry: { source_text: "Hello", output: "你好", source, target } });
    const ctrlEnterAfter = (restore: Event, ...between: Event[]) =>
      run(base(), restore, ...between, { type: "translateNow", save: true });

    it("ctrl_enter_after_restore_saves_without_translating", () => {
      const [, fx] = ctrlEnterAfter(restoreEv());
      expect(saves(fx)).toEqual([{ type: "saveHistory", entry }]);
      expect(types(fx)).not.toContain("translate");
      expect(types(fx)).not.toContain("detect");
    });

    it("ctrl_enter_after_restoring_a_picture_entry_keeps_it_a_picture_entry", () => {
      const picture: Event = { type: "restore", entry: { source_text: "Hello", output: "你好", source: "en", target: "zh-Hans", from_picture: true } };
      const [s, fx] = ctrlEnterAfter(picture);
      expect(saves(fx)).toEqual([{ type: "saveHistory", entry: { ...entry, from_picture: true } }]);
      // Also when the request is checked against the restored result (Ctrl+Enter with the restore flag gone).
      const [, fx2] = run({ ...s, restored: false }, { type: "translateNow", save: true }, resolved("zh-Hans", "Hello"));
      expect(saves(fx2)).toEqual([{ type: "saveHistory", entry: { ...entry, from_picture: true } }]);
      // A new translation of the text is the text view's own.
      const [s3] = translateAfter({ type: "pickEngine", engine: "google" });
      expect(savesOnDone(s3)).toEqual([{ type: "saveHistory", entry: { ...entry, engine: "google" } }]);
    });

    it("ctrl_enter_after_restore_keeps_a_non_default_target", () => {
      const [s, fx] = ctrlEnterAfter(restoreOf("en", "ja"));
      expect(saves(fx)).toEqual([{ type: "saveHistory", entry: { ...entry, target: "ja" } }]);
      expect(types(fx)).not.toEqual(expect.arrayContaining(["detect", "translate"]));
      expect(s.targetManual).toBe(false);
    });

    it("ctrl_enter_after_restore_keeps_a_manual_source", () => {
      const [, fx] = ctrlEnterAfter(restoreOf("zh", "zh-Hans"));
      expect(saves(fx)).toEqual([{ type: "saveHistory", entry: { ...entry, source: "zh" } }]);
      expect(types(fx)).not.toContain("detect");
      expect(types(fx)).not.toContain("translate");
    });

    it("editing_after_restore_makes_ctrl_enter_translate_normally", () => {
      const [, fx] = ctrlEnterAfter(restoreEv(), input("Hello again"));
      expect(types(fx)).toContain("detect");
      expect(saves(fx)).toEqual([]);
    });

    const savesOnDone = (s: State) => saves(finishReq(s)[1]);
    // After Ctrl+Enter following a restore and a choice change, drive the pipeline to the new translate.
    const translateAfter = (...between: Event[]) => {
      const [s, fx] = ctrlEnterAfter(restoreEv(), ...between);
      expect(saves(fx)).toEqual([]);
      return run(s, { type: "detected", detection: det("en", ["en", "zh"]) }, resolved("zh-Hans", "Hello"));
    };

    it("ctrl_enter_after_restore_and_pick_engine_translates_with_the_new_engine", () => {
      const [s, fx] = translateAfter({ type: "pickEngine", engine: "google" });
      expect(fx).toContainEqual(expect.objectContaining({ type: "translate", engine: "google" }));
      expect(savesOnDone(s)).toEqual([{ type: "saveHistory", entry: { ...entry, engine: "google" } }]);
    });

    it("ctrl_enter_after_restore_and_cycle_engine_translates_with_the_new_engine", () => {
      const [s, fx] = translateAfter({ type: "cycleEngine" });
      expect(fx).toContainEqual(expect.objectContaining({ type: "translate", engine: "google" }));
      expect(savesOnDone(s)).toEqual([{ type: "saveHistory", entry: { ...entry, engine: "google" } }]);
    });

    it("ctrl_enter_after_restore_and_cycle_source_never_saves_the_old_result_for_the_new_source", () => {
      const restored = run(base(), restoreOf("en", "zh-Hans"), { type: "detected", detection: det("en", ["en", "zh"]) })[0];
      const [s, fx] = run(restored, { type: "cycleSource" }, { type: "translateNow", save: true });
      expect(saves(fx)).toEqual([]);
      const [s2, fx2] = update(s, resolved("zh-Hans", "Hello", ZH));
      expect(fx2).toContainEqual(expect.objectContaining({ type: "translate", source: ZH }));
      expect(savesOnDone(s2)).toEqual([{ type: "saveHistory", entry: { ...entry, source: "zh" } }]);
    });

    it("ctrl_enter_then_editing_before_detect_returns_saves_nothing", () => {
      const [s0, fx0] = run(base(), input("hello"), { type: "translateNow", save: true });
      expect(types(fx0)).toContain("detect");
      const [s1, fx1] = run(s0, input("hello!"), { type: "detected", detection: det("en") }, resolved("zh-Hans", "hello!"));
      expect(saves(fx1)).toEqual([]);
      expect(saves(finishReq(s1)[1])).toEqual([]);
    });
  });
});

describe("state in Chinese", () => {
  afterEach(() => setLanguage("en"));
  const names = { lang: (c: string) => ({ en: "英语", zh: "中文" })[c] ?? c, target: (t: string) => ({ "zh-Hans": "简体中文", "en-US": "英语（美国）" })[t] ?? t };

  it("status text is Chinese", () => {
    setLanguage("zh-Hans");
    const detected = run(base(), input("hello"), { type: "detected", detection: det("en", ["en", "zh"]) }, resolved("zh-Hans"))[0];
    expect(statusText(detected, names)).toBe("识别为英语 → 简体中文");
    const manual = run(detected, { type: "cycleSource" }, resolved("en-US", "hello", ZH))[0];
    expect(statusText(manual, names)).toBe("中文（手动）→ 英语（美国）");
    const unknown = run(base(), input("???"), { type: "detected", detection: det(null) }, resolved("en-US", "???", { kind: "auto" }))[0];
    expect(statusText(unknown, names)).toBe("无法识别语言 → 英语（美国）");
    expect(noEngineText()).toBe("在设置（Ctrl+,）中配置一个引擎即可开始翻译。");
  });
});
