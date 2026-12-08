# DeepSeek engine + free Google Translate — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a first-class DeepSeek engine and a keyless, Zotero-style free Google Translate engine to the existing translator.

**Architecture:** DeepSeek reuses `OpenAiEngine` with a fixed base URL and its own model setting. Free Google implements the existing `SegmentTranslator` trait, so `MtTranslator` gives it batching and the per-block Markdown pipeline. Because the free endpoint only takes plain text, each segment's HTML is tokenized: every tag becomes `⟦n⟧`, and each keep span (inline code, links etc.) becomes one token. After translation the tokens are expanded back into HTML and passed to the existing `segment_to_markdown`.

**Tech Stack:** unchanged (Rust core + Tauri + Vite/TS); `scraper`/`html-escape` already present.

**Spec:** `docs/superpowers/specs/2026-12-08-deepseek-google-free-design.md` (and base spec `2026-12-08-translator-design.md`)

## Global Constraints
- DeepSeek: engine id `deepseek`, display name `DeepSeek`, base URL `https://api.deepseek.com/v1`, setting `deepseek_model` default `deepseek-chat`, key stored under engine id `deepseek`.
- Free Google: engine id `google-free`, display name `Google Translate (free)`, no key. Request: `POST https://translate.googleapis.com/translate_a/single?client=gtx&sl={src}&tl={tgt}&dt=t` with form body `q=<text>`; `src` = `auto` for Auto, else `SourceLang::google_code()`; `tgt` = `TargetLang::google_code()`. Response: JSON array; translation = concatenation of `[0][i][0]` strings.
- Block message (new `EngineError::Unavailable(name)`): `"{0} is unavailable right now — try again later or switch engine (Ctrl+E)"`. Triggered by HTTP 403/429 (429 after exactly one retry, 1 s later) or any 200 body that does not parse as the expected JSON (e.g. Google's "Sorry…" HTML page).
- Existing `google` engine display name becomes `Google Cloud`.
- `Settings::default().default_engine` becomes `"google-free"`. Existing settings files without `deepseek_model` must still load (`#[serde(default)]` on that field); `version` stays 1.
- All existing tests keep passing; Windows CI must stay green.

## Review Focus
1. **Free Google drops or garbles a token** (e.g. returns `⟦ 1 ⟧`, `[1]`, or omits `⟦3⟧`). Expected: spacing variants and full-width brackets are normalized. A dropped keep is still restored through `segment_to_markdown`'s existing append. Test: Task 2 `tokens_tolerate_spacing_and_drops`.
2. **Google's captcha page or a 429.** Expected: one retry on 429, then the `Unavailable` message. The block page itself maps to `Unavailable`. Tests: Task 2 `sorry_page_is_unavailable`, `429_retries_once_then_unavailable`.
3. **Old settings.json without `deepseek_model`.** Expected: loads with `deepseek-chat`, not `.bad`. Test: Task 1 `old_settings_without_deepseek_model_load`.
4. **Long input to free Google.** Expected: batches stay under a safe body size (≤ 4,500 chars of joined text per request) and the order is preserved. Test: Task 2 `batches_by_char_budget`.
5. **Segments with soft line breaks.** Expected: line breaks survive, because `<br data-s>` is a tag and therefore a token, never a raw `\n`. Covered by Task 2 `roundtrip_identity_through_tokens`.

---

### Task 1: DeepSeek engine

**Files:** Modify `crates/core/src/engine/mod.rs` (EngineId), `crates/core/src/settings.rs`, `src-tauri/src/commands.rs` (`engine_entries`, `build_engine`), `ui/src/settings-view.ts` (+ its tests); Test `crates/core/tests/engine_contract.rs`, `crates/core/tests/settings.rs`, `ui/src/settings-view.test.ts`.

**Interfaces — Produces:** `EngineId::DeepSeek` ↔ `"deepseek"`; `Settings.deepseek_model: String` (serde default `"deepseek-chat"`); a `deepseek` entry in `engine_entries` (`needs_key = true`), placed after `claude`; `build_engine("deepseek")` → `OpenAiEngine { name: "DeepSeek", base_url: "https://api.deepseek.com/v1", model: s.deepseek_model, api_key: secrets.get("deepseek") }`.

- [ ] Step 1: Failing tests:
  - `engine_id_roundtrip` covers `"deepseek"`.
  - `defaults_match_spec` asserts `deepseek_model == "deepseek-chat"` and `default_engine == "google-free"`. That second value belongs to Task 2; add it there instead if you prefer, but the test must exist by the end of Task 2.
  - `old_settings_without_deepseek_model_load`: valid v1 JSON without the field loads with `"deepseek-chat"` and creates no `.bad`.
  - `validate` rejects an empty `deepseek_model` with the new message `"DeepSeek model can't be empty"`.
  - UI: the DeepSeek key row and model field are round-tripped by `rowsToSettings`.
- [ ] Step 2: RED. Step 3: implement. Settings panel order: Claude key/model, DeepSeek key/model, Google Cloud key, DeepL key, OpenAI-compatible profiles; key rows include `deepseek`. Step 4: GREEN (core + ui tests, clippy). Step 5: commit, push, CI green.

### Task 2: Free Google Translate (Zotero-style)

**Files:** Create `crates/core/src/engine/google_free.rs`, `crates/core/src/engine/tokens.rs`; Modify `crates/core/src/engine/mod.rs` (EngineId, EngineError::Unavailable, mods), `crates/core/src/settings.rs` (default_engine), `src-tauri/src/commands.rs`, README; Test `crates/core/tests/tokens.rs`, `crates/core/tests/engine_google_free.rs`.

**Interfaces:**
- Consumes: `SegmentTranslator`, `MtTranslator`, `segment_to_markdown`, `map_reqwest_error`, `http_client`.
- Produces:
  ```rust
  // tokens.rs
  pub struct Tokenized { pub text: String, pub tags: Vec<String> }      // tags[n] = exact HTML source of token n
  pub fn tokenize(segment_html: &str) -> Tokenized;                      // every tag → ⟦n⟧; a whole `<span translate="no" …>…</span>` keep → one token; text entity-decoded
  pub fn detokenize(translated: &str, tags: &[String]) -> String;       // ⟦n⟧ (tolerating spaces inside, full-width ［］/【】 variants) → tags[n]; text re-escaped as HTML; unknown/missing tokens dropped
  // google_free.rs
  pub struct GoogleFreeEngine { pub base_url: String /* https://translate.googleapis.com */, pub client: reqwest::Client }
  impl SegmentTranslator for GoogleFreeEngine  // display_name "Google Translate (free)"; max_segments 128; max_batch_bytes 4_500
  ```
  - `translate_html` tokenizes each segment and joins the tokenized texts with `"\n"`; segments contain no raw newlines, because soft breaks are tags. It sends one POST per batch, splits the result on `"\n"` (a count mismatch → `Api(name, "unexpected response")`), and detokenizes each line.
  - `EngineId::GoogleFree` ↔ `"google-free"`. `engine_entries` puts it first, with `needs_key = false`. `build_engine` → `MtTranslator(GoogleFreeEngine{..})`.
  - The existing google entry's display name becomes "Google Cloud".
- [ ] Step 1: Failing tests:
  - `tokenize_simple`: `修复 <span translate="no" data-k="0">x</span> <strong data-d="1">重要</strong>` → text `修复 ⟦0⟧ ⟦1⟧重要⟦2⟧`, 3 tags.
  - `roundtrip_identity_through_tokens`: for every segment of the Task 9 structure sample (`to_segments`), `segment_to_markdown(seg, detokenize(tokenize(seg.html).text, tags))` equals `segment_to_markdown(seg, seg.html)`.
  - `tokens_tolerate_spacing_and_drops`: `⟦ 1 ⟧` and `【1】` are normalized; a dropped keep token still restores the keep (appended).
  - `text_is_reescaped`: translated `A & B <x>` comes out as text, not as markup.
  - wiremock `posts_gtx_form`: checks the query `client=gtx`, `dt=t`, `sl=en`, `tl=zh-CN`, and form `q` = joined tokenized text; the response is a sentences array; the output is assembled.
  - `auto_source_sends_auto`.
  - `sorry_page_is_unavailable`: a 200 HTML body → `Unavailable("Google Translate (free)")`.
  - `429_retries_once_then_unavailable`: 2 requests, then `Unavailable`.
  - `403_is_unavailable`.
  - `batches_by_char_budget`.
  - `end_to_end_markdown`: `MtTranslator(GoogleFreeEngine)` over a Markdown doc with a code block, mocked → the code block is byte-identical.
- [ ] Step 2: RED. Step 3: implement. Step 4: GREEN (core, clippy). Step 5: update the README engines section (free Google needs no key, may be blocked on some networks, and is unofficial). Step 6: commit, push, CI green.

### Task 3: Mac-style UI (option C)

**Spec:** `docs/superpowers/specs/2026-12-08-mac-style-ui-design.md` (mockup: https://claude.ai/artifact/EK43idxbqTx2i9cqYXxCrF, artboard "C · Floating card, stacked").
**Files:** Modify `ui/index.html`, `ui/src/styles.css`, `ui/src/main.ts` (render bindings for the new elements only), `ui/src/settings-view.ts` (classes/markup for the sheet look only), `ui/package.json` (+ `@fontsource/inter`, `@fontsource/jetbrains-mono`); Test `ui/src/main.test.ts`, `ui/src/settings-panel.test.ts`.
**Interfaces:** unchanged — `state.ts`, `api.ts`, `render.ts` untouched except where a test proves a needed change.
- [ ] Step 1: Failing tests (jsdom, existing mocked-api pattern):
  - `badge_shows_direction`: after a detected en → zh-Hans translation, the badge reads `EN → 中文`.
  - Manual source → the badge contains `manual`.
  - Undetermined → `? → EN`.
  - The footer has a `Rendered`/`Markdown` toggle with `aria-pressed` reflecting `state.view`.
  - The splitter keeps the input share between 20% and 70% and persists it in `localStorage` (`translator.split`).
  - The settings sheet still renders all fields (existing smoke tests stay green).
- [ ] Step 2: RED. Step 3: implement the layout and palette per the spec, with fonts imported via @fontsource (no network) and dark mode via `prefers-color-scheme`. Step 4: GREEN (vitest, tsc, build). Step 5: push, CI green; attach to the report a static HTML preview of the built UI with the api mocked (`ui/dist` opened via a scratch harness is fine), so the controller can share it.

### Task 4: App icon ("Swap")

**Decided by user:** icon option 3 "Swap" from the canvas (https://claude.ai/artifact/EK43idxbqTx2i9cqYXxCrF, artboard "App icon options"): a white rounded tile with a light grey border, a blue `EN` (#0A64D6) top-left, a near-black `中` (#1D1D1F) bottom-right, and a blue upper-right arc plus a black lower-left arc forming a two-way arrow.
**Files:** Create `src-tauri/icons/source/icon.svg` (master, with **text converted to outlines** so it never depends on installed fonts) and `src-tauri/icons/source/icon-1024.png`; regenerate `src-tauri/icons/*` with `npx tauri icon src-tauri/icons/source/icon-1024.png`.
- [ ] Step 1: Build the master SVG from the canvas source (`/tmp/claude-1005/s/620439104678/scratchpad/canvas/project/Icons.dc.html`, the "swap" icon), at 1024×1024. Render the glyphs in Inter Bold (from `ui/node_modules/@fontsource/inter`, weight 700 woff2) and Noto Sans CJK SC Bold, and convert them to paths.
- [ ] Step 2: Small-size legibility: at 32 and 16 px the arrow strokes and `EN` must stay readable. If not, make a simplified small variant (thicker strokes, no border) for the 16/32 ICO entries, and say so in the report.
- [ ] Step 3: Render the 1024 PNG with transparent corners outside the rounded tile, then generate all icons with the Tauri CLI. Check that `icon.ico` contains 16/24/32/48/64/256.
- [ ] Step 4: Contact sheet at 256/64/32/16 for the controller: `/mnt/disk2/lyc/SpecOS/Project/ui-preview/icon-final.png` (not committed).
- [ ] Step 5: Commit, push, CI green (the installer uses the new icon).
