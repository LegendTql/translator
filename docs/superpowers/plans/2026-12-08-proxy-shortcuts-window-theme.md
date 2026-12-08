# Proxy, shortcuts, auto-copy, frameless window, themes — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make engines work behind the user's proxy, add the focus/Ctrl+L/Ctrl+D/auto-copy behaviours, turn the window into the rounded card itself, and add an Appearance section.

**Architecture:** The core gets proxy-aware client construction (`http_client(proxy: Option<&str>)`). The Tauri shell rebuilds the client when settings change and lists system fonts. The UI handles focus, shortcuts, auto-copy, the frameless chrome and theme CSS variables.

**Tech Stack:** existing; reqwest features `system-proxy` and `socks`; font listing via the `fontdb` crate (pure Rust, reads system font dirs on Windows); `@tauri-apps/api/window` for drag/minimize/close.

**Spec:** `docs/superpowers/specs/2026-12-08-proxy-shortcuts-window-theme-design.md`

## Global Constraints
- Settings additions, all with serde defaults; `version` stays 1:
  - `proxy_url: Option<String>` (None)
  - `auto_copy: bool` (true)
  - `theme_mode: "system"|"light"|"dark"` ("system")
  - `accent: String` ("#0A64D6")
  - `ui_font: String` ("")
  - `code_font: String` ("")
  - `font_size: u32` (15, range 12–20; the exact input/output text size — Ruling 4)
- New `SettingsError` messages, verbatim:
  - `"Proxy must start with http://, https:// or socks5://"`
  - `"Accent must be a colour like #0A64D6"`
  - `"Text size must be between 12 and 20"`
  - `"Theme must be system, light or dark"`
- Unreachable wording:
  - Cloud: `"Can't reach {url} — check your internet connection or proxy (Settings › Network)"`
  - Base URL host `localhost`/`127.0.0.1`/`[::1]`: keep `"Can't reach {url} — is the server running?"`
- Shortcuts: Ctrl+L = clear input + focus; Ctrl+D = switch direction. All other shortcuts unchanged.
- Window: `decorations: false`, `transparent: true`, `shadow: false`. Header is the drag region. Minimize/close buttons. Edge resize still works. Capabilities add only `core:window:allow-start-dragging`, `allow-minimize`, `allow-close`, `allow-toggle-maximize`.
- Security properties unchanged: CSP, DOMPurify, opener for links, keys never in the UI.
- Windows CI must stay green after every task.

## Review Focus
1. **Proxy URL with credentials** (`http://user:pass@host:port`). It must never appear in errors, logs or the UI after saving. The field shows the value but errors redact the password. Test in Task 1.
2. **Old settings.json without the new fields** loads with defaults and no `.bad`. Tests in Tasks 1 and 3.
3. **Auto-copy racing a newer request.** Copy only on `done` for the current seq and only non-empty output. Test in Task 2.
4. **Ctrl+L while a translation streams.** Cancels the job, clears output, no stale chunks appear. Test in Task 2.
5. **Font name with quotes or odd characters** from the font list or a tampered settings file. Applied via CSS custom property with proper quoting, never interpolated into a style string unescaped. Test in Task 4.

---

### Task 1: Proxy support and clearer network errors
**Files:** `crates/core/Cargo.toml` (reqwest features + `system-proxy`, `socks`), `crates/core/src/engine/mod.rs` (`http_client(proxy: Option<&str>) -> Result<reqwest::Client, String>`; `map_reqwest_error` wording rule), `crates/core/src/settings.rs` (`proxy_url` + validation), `src-tauri/src/commands.rs` + `main.rs` (client stored in state, rebuilt in `save_settings`; the proxy fails to build → settings save refused with the message), `ui/src/settings-view.ts` (Network section: one text field "Proxy (optional)" with help "Leave empty to use Windows' proxy settings"), README.
- [ ] Failing tests:
  - `http_client` with `Some("http://127.0.0.1:<wiremock>")` sends an absolute-form request to the mock proxy for `http://example.invalid/x`.
  - `None` builds fine.
  - Invalid scheme → validate error message.
  - `unreachable_wording_cloud_vs_local`: `map_reqwest_error` against a closed port at `http://127.0.0.1:9` keeps "is the server running?", while a cloud URL (simulate via a helper `is_local_url`) gets the new wording. Unit-test `is_local_url` and the message builder.
  - `old_settings_without_new_fields_load` (all Task 1–4 fields).
  - Proxy credentials never appear in `Display` of any error (`redact_proxy`).
- [ ] RED → implement → GREEN (core, clippy, UI). Push, CI green.

### Task 2: Focus, Ctrl+L / Ctrl+D, auto-copy
**Files:** `ui/src/state.ts` (new event `clearInput` → like a blank input, plus a `focusInput` effect; `done` → `copy` effect when `autoCopy` and the output is non-empty), `ui/src/main.ts` (window focus listener via `getCurrentWindow().onFocusChanged` and `window` `focus` → focus the input unless the settings sheet is open; shortcuts), `crates/core/src/settings.rs` (`auto_copy`), settings UI toggle under Behaviour, footer hint text (`Ctrl+L clear · Ctrl+D switch direction`), README.
- [ ] Failing tests:
  - `ctrl_l_clears_and_focuses`
  - `ctrl_l_while_streaming_cancels_and_ignores_late_chunks`
  - `ctrl_d_switches_source` (the old cycleSource tests are re-keyed)
  - `auto_copy_on_done_only_for_current_seq_and_nonempty`
  - `no_auto_copy_on_error`
  - `auto_copy_off_respected`
  - `focus_event_focuses_input_unless_settings_open`
- [ ] RED → implement → GREEN. Push, CI green.

### Task 3: Frameless rounded window
**Files:** `src-tauri/tauri.conf.json` (window: decorations false, transparent true, shadow false), `src-tauri/capabilities/default.json` (the 4 permissions), `ui/index.html` + `ui/src/styles.css` (transparent `html, body`; card fills the window minus a 10 px transparent margin with a CSS shadow; header `data-tauri-drag-region`; min/close buttons with aria-labels and the existing focus ring), `ui/src/main.ts` (button handlers via `getCurrentWindow()`; double-click header toggles maximize).
- [ ] Failing tests (jsdom, mock `@tauri-apps/api/window`):
  - Minimize/close buttons call the right API.
  - The header has `data-tauri-drag-region` and interactive children (selects, buttons) do not.
  - The config test reads `tauri.conf.json` and asserts decorations/transparent/shadow and that capabilities contain exactly the needed window permissions.
- [ ] RED → implement → GREEN. Regenerate the preview screenshots (light/dark) into `/mnt/disk2/lyc/SpecOS/Project/ui-preview/` (not committed). Push, CI green.

### Task 4: Appearance section
**Files:** `crates/core/src/settings.rs` (theme fields + validation), `src-tauri/src/commands.rs` (`list_fonts` using `fontdb::Database::load_system_fonts`, families sorted + deduplicated), `ui/src/theme.ts` (new, pure: `applyTheme(settings, root)` sets CSS variables `--accent`, `--accent-strong` (auto-darkened to ≥4.5:1 with white), `--font-ui`, `--font-code`, `--font-size`, and `data-theme` on `<html>`), `ui/src/styles.css` (consume the variables; `[data-theme=light|dark]` overrides `prefers-color-scheme`), `ui/src/settings-view.ts` (Appearance section with live preview and revert on Cancel), `ui/src/api.ts` (`listFonts`).
- [ ] Failing tests:
  - Core: defaults, validation messages, old-file load.
  - `theme.ts`: `accent_contrast_autodarken` (e.g. `#7FD3FF` → button colour with ≥4.5:1 against white); `font_names_are_quoted_safely` (a name with `"` and `;` cannot break out of the CSS value); `theme_mode_sets_data_attribute`; `size_clamped`.
  - Settings panel: Appearance renders, a change previews live, Cancel reverts.
  - Tauri: a `list_fonts` unit test (non-empty on CI Windows; sorted/unique).
- [ ] RED → implement → GREEN. Regenerate previews, including one with a custom accent and font size 18. Push, CI green.

### Task 5: Layout — stacked or side by side
**Spec:** §7. **Files:** `crates/core/src/settings.rs` (`layout`; validate `"Layout must be stacked or side"`), `ui/src/main.ts` (footer toggle, persist via saveSettings), `ui/src/styles.css` (`[data-layout=side]` grid, vertical splitter, <760 px fallback), splitter code (orientation-aware, per-layout storage keys + migration), `ui/src/settings-view.ts` (Appearance › Layout).
- [ ] Failing tests:
  - core default and validation
  - `layout_toggle_switches_and_persists`
  - `splitter_vertical_in_side_layout_clamps_20_70`
  - `split_storage_per_layout_and_migrates_old_key`
  - `narrow_width_side_falls_back` (class/attribute check)
- [ ] RED → implement → GREEN. Regenerate the side-by-side preview screenshots (light/dark) into ui-preview/. Push, CI green.

### Task 6: Quick jump
**Spec:** §8. **Files:** create `ui/src/align.ts` (pure: `sourceBlocks(md) -> {start,end,kind}[]` mirroring the core inline-run rules for p/h/li/td and code blocks; `splitSentences(text) -> ranges`; `pairBlocks`, `pairSentences`); create `ui/src/jump.ts` (DOM: output block collection, highlight wrap/unwrap, textarea mirror overlay, caret placement); modify `ui/src/main.ts` (click/selection listeners, Esc, clear on input), `ui/src/styles.css` (highlight colours in both themes, ≥ 3:1 against background for the highlight edge).
- [ ] Failing tests:
  - `align.ts`:
    - blocks for heading/list/table/code samples (same structure sample as the core tests)
    - sentence split with EN and ZH punctuation, not splitting inside `` `a.b` `` or URLs
    - pairing returns null on count mismatch
  - `jump.ts` (jsdom):
    - click in an output sentence → input mirror highlights the right range and the caret moves
    - selecting in the input → the output span highlighted and `scrollIntoView` called
    - mismatch → block-level fallback
    - Esc clears
    - editing clears
    - no innerHTML used (spy)
    - raw Markdown view → no jump
- [ ] RED → implement → GREEN. Push, CI green.
