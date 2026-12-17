// LaTeX formula delimiters, with the same rules as crates/core/src/math.rs, so the pane renders exactly the
// formulas the engines were kept from translating: inline $…$ and \(…\), display $$…$$ and \[…\].
// $…$ follows Pandoc's price rule: the opening $ is not followed by whitespace, the closing $ is not preceded
// by whitespace and not followed by an ASCII digit. A backslash escapes the next character, so \$ is a literal
// dollar sign. No formula crosses a blank line or a backtick, and none is blank. A \[…\] holding only a citation
// (\[1\], \[2, 4–6\]) is not a formula. Code is never math: marked tokenizes code before these positions are reached.

export interface MathMatch {
  /** The formula with its delimiters, as written. */
  raw: string;
  /** The LaTeX between the delimiters. */
  tex: string;
  display: boolean;
}

// ASCII whitespace, as Rust's u8::is_ascii_whitespace.
const isSpace = (c: string | undefined) => c === " " || c === "\t" || c === "\n" || c === "\f" || c === "\r";
const isDigit = (c: string | undefined) => c !== undefined && c >= "0" && c <= "9";

// The content of an escaped citation such as \[1\] or \[2, 4–6\]: only digits, commas, hyphens, en dashes and spaces.
const CITATION = /^[0-9,\-– ]*$/;

/** True when the text from `i` (just after a line break) is a line of only spaces and tabs. */
function startsBlankLine(s: string, i: number): boolean {
  while (s[i] === " " || s[i] === "\t" || s[i] === "\r") i++;
  return i >= s.length || s[i] === "\n";
}

/** Index just past the closing delimiter of a formula whose content starts at `from`, or -1. */
function findClose(s: string, from: number, close: string): number {
  let j = from;
  while (j < s.length) {
    if (s.startsWith(close, j) && (close !== "$" || (!isSpace(s[j - 1]) && !isDigit(s[j + 1])))) {
      const content = s.slice(from, j);
      return [...content].every(isSpace) || (close === "\\]" && CITATION.test(content)) ? -1 : j + close.length;
    }
    const c = s[j];
    if (c === "`" || (c === "\n" && startsBlankLine(s, j + 1))) return -1;
    j += c === "\\" ? 2 : 1;
  }
  return -1;
}

/** The formula starting at `at` in `s`, if one does. */
export function matchMath(s: string, at = 0): MathMatch | null {
  const a = s[at];
  const b = s[at + 1];
  let open: number;
  let close: string;
  let display: boolean;
  if (a === "\\" && b === "(") [open, close, display] = [2, "\\)", false];
  else if (a === "\\" && b === "[") [open, close, display] = [2, "\\]", true];
  else if (a === "$" && b === "$") [open, close, display] = [2, "$$", true];
  else if (a === "$" && b !== undefined && !isSpace(b)) [open, close, display] = [1, "$", false];
  else return null;
  const end = findClose(s, at + open, close);
  if (end < 0) return null;
  return { raw: s.slice(at, end), tex: s.slice(at + open, end - close.length), display };
}

/** [start, end) of each formula in `s`, scanning left to right as core does (code is not excluded here). */
export function mathSpans(s: string): Array<[number, number]> {
  const spans: Array<[number, number]> = [];
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c !== "\\" && c !== "$") {
      i++;
      continue;
    }
    const m = matchMath(s, i);
    if (m) {
      spans.push([i, i + m.raw.length]);
      i += m.raw.length;
    } else {
      // An escape, or a failed opener of two characters ($$, \(, \[), is skipped whole, as in core.
      i += c === "\\" || s[i + 1] === "$" ? 2 : 1;
    }
  }
  return spans;
}
