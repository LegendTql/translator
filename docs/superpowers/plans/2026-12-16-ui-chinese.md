# Chinese Interface Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a new setting, Settings › Appearance › Interface language (Follow Windows / English / 简体中文), switches all of the
app's own text between English and Simplified Chinese without a restart.

**Architecture:** One setting, `ui_language`, which Rust resolves to `en` or `zh-Hans`. "Follow Windows" uses the Windows UI
language. Two layers translate the app:
- **Rust:** a small message table, selected from that setting, translates the user-facing messages Rust produces (errors,
  notification).
- **UI:** a typed table pair (`en.ts` as the source of keys, `zh-Hans.ts` typed against it) and `t(key, params)`.
  - `index.html` text is marked with `data-i18n*` attributes and filled in by `applyStaticText()`.

**Tech Stack:** Rust (`translator-core`, `src-tauri`, `windows` 0.62), TypeScript, vitest + jsdom.

**Spec:** `docs/superpowers/specs/2026-12-16-ui-chinese-design.md`

## Global Constraints
- **Setting:** `ui_language: String`, one of `"system"`, `"en"` or `"zh-Hans"`, with `#[serde(default)]` → `"system"`.
  An invalid value fails validation like other settings.
- **Resolution:**
  - `"system"` becomes `"zh-Hans"` when the Windows user UI language's primary language is Chinese (any `zh-*`, via
    `GetUserDefaultUILanguage`), and `"en"` otherwise.
  - Off Windows (the Linux dev server), it is always `"en"`.
  - The resolved value is sent to the UI with the settings, so both layers agree.
- **On Save:** a change applies immediately, in the whole window and in later Rust messages, with no restart.
- **Not translated:** product and engine names (Google, Google Translate (free) → "Google 翻译（免费）" is allowed only for
  the descriptive part, DeepL, Claude, DeepSeek, OpenAI); key names (Ctrl, Shift, Alt, Enter, Esc, Space); user content; and
  engine output.
- **Language menus:** names follow the interface language: English → "English", "Chinese (Simplified)"; Chinese → "英语",
  "简体中文".
- **Completeness:**
  - `zh-Hans.ts` is typed `Record<keyof typeof en, string>` (or an equivalent), so a missing key fails `tsc`.
  - A vitest test checks that every `{param}` in each English string appears in its Chinese string, and the reverse.
  - The Rust table has a test that every message has both languages.
- **Tests stay in English:** test settings use `ui_language: "en"`, and existing assertions on English text keep passing
  unchanged.
- **Privacy:** no secret, key, clipboard or user text appears in any message (as today).
- **Commands:**
  - `cargo test -p translator-core`
  - `cargo clippy -p translator-core --all-targets -- -D warnings`
  - `cd ui && npx vitest run && npx tsc --noEmit -p .` (Node at `$HOME/.nvm/versions/node/v22.23.5/bin`)
  - Never run `cargo fmt`.
  - Windows CI must be green on the final commit, because `src-tauri` only builds there.
- **Docs:** the README gets one line in Settings about Interface language, and a numbered acceptance step at the end of the
  checklist.

## Review Focus
1. Text built by concatenation ("Saved " + n + " items") or placed in `title` / `aria-label` / `placeholder` attributes: none
   may stay English when the language is Chinese.
2. Switching language while the picture view, History or a toast is open: the open screen updates, or is rebuilt on its next
   render; no mixed-language leftovers after reopening.
3. Rust errors shown in the UI (network failure, bad key, picture errors, shortcut taken): Chinese when the language is
   Chinese, and the "X error:" prefix stripping in `picture.rs` still works in both languages.
4. A settings file from v0.1.0 (no `ui_language`) loads as `"system"`, and saving it writes the field.
5. Long Chinese strings fit in their buttons and menus at the default window size (640×380 minimum). Check the CSS for fixed
   widths.

---

### Task 1: The setting and Rust messages

**Files:**
- Modify: `crates/core/src/settings.rs`; `crates/core/tests/settings.rs`; `src-tauri/src/commands.rs` (settings DTO, apply
  on save); `src-tauri/Cargo.toml` (`windows` feature `Win32_Globalization`, if needed); and the Rust files whose messages
  reach the user (`crates/core/src/engine/*.rs` error Display, `src-tauri/src/picture.rs`, `src-tauri/src/clipboard.rs`,
  `src-tauri/src/ocr.rs`, `src-tauri/src/commands.rs`)
- Create: `crates/core/src/i18n.rs` (`UiLang` and the message table)

**Interfaces:**
- Produces:
  - `pub enum UiLang { En, ZhHans }`
  - `pub fn set_ui_lang(l: UiLang)` and `pub fn ui_lang() -> UiLang` (a process-wide atomic)
  - `pub fn resolve(setting: &str, system_is_chinese: bool) -> UiLang`
  - In Rust messages: `tr(en: &str, zh: &str)`, or a keyed table (builder's choice), used by every user-facing Rust string.
  - `src-tauri` sets the language at startup and on every successful settings save.
  - The settings DTO gains `ui_language_resolved: "en" | "zh-Hans"`.
- Tests:
  - `ui_language_defaults_to_system`
  - `old_settings_file_loads_ui_language_system`
  - `invalid_ui_language_is_rejected`
  - `resolve_system_follows_windows`
  - `every_rust_message_has_both_languages`
  - `engine_error_messages_follow_ui_lang`: set `ZhHans`, then format a network error; it is Chinese. Set `En`; it is English.
    Reset the language at the end (the tests share the global).
- [ ] Write the failing tests, then implement, run the suites, and commit: `feat(core): interface language setting and
  Chinese Rust messages`.

### Task 2: The UI string layer and the static page

**Files:**
- Create: `ui/src/i18n.ts`, `ui/src/i18n/en.ts`, `ui/src/i18n/zh-Hans.ts`, and `ui/src/i18n.test.ts`
- Modify: `ui/index.html` (`data-i18n`, `data-i18n-title`, `data-i18n-aria-label`, `data-i18n-placeholder`); `ui/src/api.ts`
  (`ui_language`, `ui_language_resolved` on Settings); and `ui/src/main.ts` (call `setLanguage` from the settings at startup,
  then `applyStaticText()`)

**Interfaces:**
- Produces:
  - `t(key: MessageKey, params?: Record<string, string | number>): string`
  - `setLanguage(l: "en" | "zh-Hans"): void`, `currentLanguage()`, `applyStaticText(root?: ParentNode): void`
  - `type MessageKey = keyof typeof en`
- Tests:
  - `t returns English by default and Chinese after setLanguage`
  - `params are substituted`
  - `applyStaticText fills text, title, aria-label and placeholder`
  - `every key's params match across languages`
  - `index.html has no visible English text outside data-i18n`: load `index.html` into jsdom, apply Chinese, and assert that
    no text node or `title` / `aria-label` / `placeholder` still equals its English value. A small allow-list covers product
    and key names.
- [ ] Write the failing tests, implement, run vitest and tsc, and commit: `feat(ui): string tables and a translated main
  page`.

### Task 3: Translate every UI module

**Files:**
- Modify: every non-test `ui/src/*.ts` that produces visible text: `main.ts`, `settings-view.ts`, `history-view.ts`,
  `help-view.ts`, `picture-view.ts`, `toast.ts`, `clipboard.ts`, `state.ts`, `shortcut.ts`, `history.ts`, and `jump.ts` as
  applicable. Also `ui/src/i18n/en.ts` and `ui/src/i18n/zh-Hans.ts`.

**Interfaces:**
- Consumes: `t` and `MessageKey` from Task 2.
- Every literal user-visible string goes through `t`. Dates in History use the interface language (`Intl` with `zh-CN` or
  `en-US`, e.g. "今天", "12月7日 周一").
- Tests:
  - The existing English tests pass unchanged.
  - New `*.test.ts` cases switch to Chinese and assert at least one Chinese string in each view:
    - the Settings section titles
    - the History empty state, "No matches" and the day headings
    - the Help heading
    - the picture status "Reading…" → "正在识别…"
    - one toast
- [ ] Write the failing Chinese tests per view, convert the view, and commit per view or two (`feat(ui): Chinese <view>`).

### Task 4: The setting control, live switching and language names

**Files:**
- Modify: `ui/src/settings-view.ts`; `ui/src/main.ts`; the language-menu code (source and target menus, and the picture
  target menu); and `README.md`

**Interfaces:**
- Settings › Appearance gets an "Interface language" select. Its options always show in their own language: "Follow
  Windows / 跟随系统" (shown in the current language), "English" and "简体中文".
- On a Save that changes it, the UI re-applies `setLanguage(resolved)`, calls `applyStaticText()`, and re-renders open views,
  menus and the status line.
- Language names in the menus come from a UI-side map keyed by language code, for both languages.
- Tests:
  - `saving Chinese switches the page without reload`: `#translate` / header tooltips become Chinese.
  - `follow windows uses resolved language`.
  - `language menus show Chinese names in Chinese`.
  - `open settings panel re-renders in the new language after save`.
- [ ] Write the failing tests, implement, add the README line and the acceptance step, and commit: `feat(ui): switch the
  interface language in Settings`.

### Task 5: Wording pass and the Windows check
- [ ] Read every `zh-Hans.ts` string, and every Rust Chinese string, once in context. Use consistent terms (翻译, 原文, 译文,
  引擎, 历史记录, 收藏, 设置, 剪贴板, 图片). Use full-width punctuation in Chinese sentences, and no machine-translation
  phrasing.
- [ ] Push and watch the `windows` workflow until it is green. Record the run id.
- [ ] Write a short glossary of the chosen terms in the report for the user to review.
