# Chinese interface — design (issue #2)

Status: approved by the user on 2026-12-16 ("yes, go ahead and implement it").

## Intent
Many users read Chinese first. Every piece of the app's own text is English today. The issue asks for a
Chinese interface.

## Goals
- **New setting:** Settings › Appearance › **Interface language**, with three choices:
  - Follow Windows (`"system"`, the default; Chinese when the Windows UI language is any `zh-*`, otherwise
    English)
  - English (`"en"`)
  - 简体中文 (`"zh-Hans"`)
- **Takes effect on Save,** without a restart.
- **Everything the app itself says is translated:**
  - `index.html` labels, buttons, tooltips, `aria-label`s, placeholders
  - Settings, History, Help and the picture view
  - toasts, status lines, error messages, confirmation text
  - user-facing messages produced in Rust: engine and network errors, picture errors, shortcut errors, the
    clipboard notification
- **Names stay as they are:**
  - product and engine names (Google, DeepL, Claude, DeepSeek, OpenAI)
  - keyboard key names (Ctrl, Shift, Enter)
- **Language names in the language menus** follow the interface language (英语 / 中文 when Chinese).
- **One string table per language.** The English table is the source of keys. The Chinese table is typed so
  that a missing key fails `tsc`. Rust gets its own small table, selected from the same setting.

## Non-goals
- A Chinese README (later).
- Traditional Chinese or other languages. The design must make adding one a matter of adding a table.
- Translating user content, history or engine output (that's the translator's job, not the UI's).

## Constraints
- Existing tests keep running in English: English is the language when the setting resolves to `en`, and the
  test settings use `"en"`.
- Settings files without the field load as `"system"`.
- No string may leak secrets (same rules as today).
- `cargo test`, Clippy `-D warnings`, vitest and `tsc` pass. Windows CI is green.
- The Chinese wording is written by Claude and then checked by the user.

## Approaches considered
1. **Hand-rolled typed tables (chosen).** One `t("key", params)` function, with `en.ts` as the source and
   `zh-Hans.ts` typed as `Record<keyof typeof en, string>`. No dependency, the type check guarantees
   completeness, and tests can assert exact strings.
2. **An i18n library (i18next etc.).** Rejected: a runtime dependency and loose typing, for features (plurals
   in many languages, lazy loading) we don't need.
3. **Rust returns message keys and the UI translates everything.** Rejected for now: it would turn every Rust
   error into a key and parameters, which is a much bigger change. Rust gets its own small table instead.

## Left to the builder
- Key naming.
- How Rust learns the current language (e.g. a global set from settings on load and on save).
- How the Windows UI language is read for "Follow Windows" (e.g. `GetUserDefaultUILanguage` in Rust, or
  `navigator.language` in the webview, whichever is reliable on Windows).
