# LaTeX Math Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Formulas in `$…$`, `\(…\)`, `$$…$$` and `\[…\]` are never translated by any engine, and the output pane
renders them with KaTeX.

**Architecture:**
- A core `math` module finds formula spans with one rule set.
- LLM engines get math placeholders through the existing `protect`/`StreamRestorer` path.
- MT engines get math as `Keep` items in `segments.rs`.
- The UI adds a marked extension that renders the same spans with bundled KaTeX, and copies them as MathML.

**Tech Stack:** Rust (`translator-core`, pulldown-cmark 0.13), TypeScript (marked 18, DOMPurify 3, new `katex`
dependency), vitest + jsdom.

**Spec:** `docs/superpowers/specs/2026-12-16-latex-math-design.md`

## Global Constraints
- **Delimiters:** inline `$…$` and `\(…\)`; display `$$…$$` and `\[…\]`. Nothing else is math.
- **`$…$` price rule:** the opening `$` is not followed by whitespace; the closing `$` is not preceded by whitespace and not
  followed by an ASCII digit; `\$` is a literal dollar sign and never a delimiter; an inline `$…$` doesn't cross a blank line.
- **No math inside code:** text inside inline code spans and fenced or indented code blocks is never math.
- **LLM math placeholder:** `@@MATH_<n>@@`, numbered from 1 in source order. It is distinct from `@@CODE_BLOCK_<n>@@`. The
  restorer brings formulas back byte-for-byte, including across chunk boundaries.
  - A placeholder the model drops is appended at the end with a notice, the way code blocks are.
- **The LLM system prompt names both placeholder kinds** and says formulas stay exactly as they are.
- **MT engines:** each formula becomes one `Keep` (`<span translate="no" data-k=…>`), restored verbatim. An engine that returns
  the HTML unchanged reproduces the input byte-for-byte.
- **KaTeX:**
  - Bundled through npm and Vite. Its CSS and fonts are served from the app; the CSP is unchanged.
  - `throwOnError: false`, `trust: false`, `strict: "ignore"`, `maxExpand: 1000`.
  - A formula that fails to parse shows its LaTeX source in a `<code class="math-error">`.
- **Sanitising:** DOMPurify still runs on all output. The config is widened only for KaTeX's own output: MathML tags and
  attributes, plus `class` and `style` on spans. No `href`, event handlers or `<script>` get through.
- **Copy (Markdown):** the LaTeX source, unchanged.
- **Copy formatted:** formulas as MathML only (`output: "mathml"`), wrapped as KaTeX does (`<math>` with an `<annotation
  encoding="application/x-tex">`).
- **Commands:**
  - `cargo test -p translator-core`
  - `cargo clippy -p translator-core --all-targets -- -D warnings`
  - `cd ui && npx vitest run && npx tsc --noEmit -p .` (Node at `$HOME/.nvm/versions/node/v22.23.5/bin`)
  - Never run `cargo fmt`.
  - Windows CI (`.github/workflows/windows.yml`) must be green on the final commit.
- **Docs:** the README gets a "Formulas" note under translation and a numbered acceptance step at the end of the checklist.
  Help gets one line.

## Review Focus
1. Prices and shell text: "It costs $5 and $10", "echo $HOME and $PATH", "$ 5" and "5$" are not math, and render and
   translate as plain text.
2. Math-like text in code: `` `$x$` ``, and a fenced block containing `$$a$$`. It is untouched and never rendered.
3. The streamed LLM output splits `@@MATH_12@@` across chunks: it is still restored exactly.
4. KaTeX abuse: `\href{javascript:alert(1)}{x}`, `\url{…}`, `\htmlClass`, and a 10k-character macro bomb. They render as
   harmless text or an error, with no link or script, and the UI doesn't hang.
5. A formula in a table cell, a list item and a blockquote. It is protected and rendered in place, and the table stays a table.

---

### Task 1: Core formula finder

**Files:**
- Create: `crates/core/src/math.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/math.rs`

**Interfaces:**
- Produces: `pub struct MathSpan { pub range: std::ops::Range<usize>, pub display: bool }` and
  `pub fn math_spans(md: &str) -> Vec<MathSpan>`. Spans are in source order and don't overlap. `range` covers the delimiters.
- Consumes: `md::code_block_ranges`, and the inline-code positions (from pulldown-cmark offsets) to skip code.

- [ ] **Step 1: Write the failing tests.**
  - `finds_the_four_delimiters`: `"a $x^2$ b \\(y\\) c $$z$$ d \\[w\\]"` gives 4 spans with `display` false, false, true, true.
  - `prices_are_not_math`: `"It costs $5 and $10"`, `"$ 5$"`, `"5$ and $6"` and `"echo $HOME and $PATH"` give no spans.
  - `escaped_dollar_is_text`: `"\\$5 and $x$"` gives exactly 1 span (`$x$`).
  - `code_is_never_math`: `` "`$x$` and\n```\n$$a$$\n```" `` gives no spans.
  - `display_math_spans_lines`: `"$$\na+b\n$$"` gives 1 display span over the whole text.
  - `inline_math_stops_at_blank_line`: `"$a\n\nb$"` gives no spans.
  - `math_in_table_cell_and_list`: each formula is found once.
- [ ] **Step 2:** Run `cargo test -p translator-core --test math`. Expected: FAIL (module missing).
- [ ] **Step 3:** Implement `math_spans` as a single left-to-right scanner over the text outside code ranges.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit: `feat(core): find LaTeX formulas in Markdown`.

### Task 2: LLM engines keep formulas

**Files:**
- Modify: `crates/core/src/protect.rs`, `crates/core/src/run.rs` (only if `Protected` changes shape), and
  `crates/core/src/engine/prompt.rs`
- Test: the existing protect tests file, plus new tests

**Interfaces:**
- Consumes: `math::math_spans`.
- Produces: `protect()` replaces code blocks (existing) and formulas (new). `Protected` carries what the restorer needs for
  both kinds. `StreamRestorer::new`, `push` and `finish` restore `@@MATH_n@@` exactly as they do code blocks, including the
  moved-to-end notice for a missing one. `is_only_placeholders` treats math placeholders and whitespace as "only
  placeholders".

- [ ] **Step 1: Write the failing tests.**
  - `protects_inline_and_display_math`: the protected text contains `@@MATH_1@@` and `@@MATH_2@@`, and restoring gives back
    the input exactly.
  - `restores_math_split_across_chunks`: the chunks are `"a @@MA"`, `"TH_1"` and `"@@ b"`.
  - `missing_math_placeholder_is_appended_with_notice`.
  - `math_and_code_numbering_are_independent`.
  - `prompt_mentions_math_placeholders`: the system prompt contains `@@MATH_1@@`, and the word "formulas" or "LaTeX".
- [ ] **Step 2:** Run the tests. Expected: FAIL.
- [ ] **Step 3:** Implement. The math placeholder is inline: it stays in its sentence, not on its own line. The prompt tells
  the model to keep each `@@MATH_n@@` exactly where it belongs in the sentence.
- [ ] **Step 4:** Run the whole core suite. Expected: PASS, with the existing protect and run tests unchanged.
- [ ] **Step 5:** Commit: `feat(core): formulas sent to AI engines come back unchanged`.

### Task 3: MT engines keep formulas

**Files:**
- Modify: `crates/core/src/engine/segments.rs`
- Test: the existing segments tests, plus new tests

**Interfaces:**
- Consumes: `math::math_spans` on each run's source.
- Produces: each formula is a `Keep`, emitted as `<span translate="no" data-k="…">…</span>`.

- [ ] **Step 1: Write the failing tests.**
  - `math_is_a_keep`: the HTML for `"Let $x^2$ be"` contains `translate="no"` around `$x^2$`, and the round trip with
    identity HTML is byte-identical.
  - `translated_segment_keeps_formula`: the engine returns translated words around the span, and `$x^2$` comes back verbatim.
  - `price_text_is_not_kept`: `"It costs $5 and $10"` contains no keep span.
  - `display_math_in_paragraph`.
- [ ] **Step 2:** Run the tests. Expected: FAIL.
- [ ] **Step 3:** Implement it with the existing Keep machinery. Make sure pulldown-cmark's own emphasis parsing inside a
  formula (`$a_1 * b_2$`) can't split a keep.
- [ ] **Step 4:** Run the tests. Expected: PASS, with the existing segments tests unchanged.
- [ ] **Step 5:** Commit: `feat(core): formulas sent to Google and DeepL come back unchanged`.

### Task 4: Render formulas in the output pane and copy them as MathML

**Files:**
- Modify: `ui/package.json` (add `katex`), `ui/src/render.ts`, `ui/src/styles.css` or the KaTeX CSS import, `ui/src/main.ts`
  (only if needed), `ui/src/help-view.ts`, `README.md`
- Test: `ui/src/render.test.ts` (new tests), plus any existing tests the copy payload touches

**Interfaces:**
- Produces: `renderMarkdown(md)` renders formulas as KaTeX HTML+MathML. `copyPayloads(md).html` has formulas as MathML.
  `copyPayloads(md).markdown` is unchanged.
- The UI tokenizer follows the same Global Constraints rules as core `math_spans`. Mirror the core test cases as vitest cases.

- [ ] **Step 1: Write the failing tests.**
  - `renders inline and display math`: the output contains `class="katex"` and `class="katex-display"`.
  - `prices stay text`: `"It costs $5 and $10"` renders with no `.katex`.
  - `code is not math`.
  - `bad formula shows source`: `"$\\frac{$"` gives `code.math-error` containing the source.
  - `href is not trusted`: `"$\\href{javascript:alert(1)}{x}$"` renders with no `a[href]` and no `javascript:` in the HTML.
  - `copy formatted uses MathML`: the html contains `<math` and `application/x-tex`, and no `class="katex-html"`.
  - `copy markdown keeps source`.
- [ ] **Step 2:** Run `npx vitest run src/render.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implement a marked extension (inline and block tokenizers) that calls `katex.renderToString` with the Global
  Constraints options. Widen the DOMPurify config only for KaTeX output. Import KaTeX's CSS so Vite bundles its fonts.
  Add the Help line, the README note and the acceptance step.
- [ ] **Step 4:** Run the full vitest suite and `tsc`. Expected: PASS.
- [ ] **Step 5:** Commit: `feat(ui): formulas render in the translation and paste into Word as equations`.

### Task 5: Windows build check
- [ ] Push the branch and watch the `windows` workflow (`gh run watch <id> --exit-status`). The installer builds with the
  KaTeX fonts bundled. If CI fails, fix and push until green. Record the run id.
