// Quick jump alignment (spec §8), pure: no DOM. The input's blocks come from marked's lexer, the same one
// the output is rendered with, so their kinds and order match the output's block elements. Blocks pair by
// kind and order, sentences inside a pair by index, each only when both sides have the same count.
import type { Token, Tokens } from "marked";
import { lexMarkdown } from "./render";

/** "text": paragraph, heading, list item text, table cell. "code": a code block. */
export type Kind = "text" | "code";
export interface Span {
  start: number;
  end: number;
}
export interface Block extends Span {
  kind: Kind;
}

// ---- Source blocks ----

/**
 * Finds block text in the source. Marked strips container prefixes (`> `, list indentation) from nested
 * tokens, so their `raw` is not a slice of the source: each non-blank line is searched for in order instead,
 * from `pos` and within the current top-level token.
 */
class Locator {
  pos = 0;
  limit: number;
  constructor(readonly src: string) {
    this.limit = src.length;
  }

  private indexOf(line: string, from: number): number {
    const at = this.src.indexOf(line, from);
    return at >= 0 && at + line.length <= this.limit ? at : -1;
  }

  /** The span from the first to the last line of `text` found; an empty span at `pos` if none is. */
  find(text: string): Span {
    let start = -1;
    let end = this.pos;
    for (const raw of text.split("\n")) {
      const line = raw.trim();
      if (line === "") continue;
      const at = this.indexOf(line, end);
      if (at < 0) continue;
      if (start < 0) start = at;
      end = at + line.length;
    }
    if (start < 0) return { start: this.pos, end: this.pos };
    this.pos = end;
    return { start, end };
  }

  /** Moves past `token` (e.g. a list marker) if it is found. */
  skip(token: string): void {
    const at = this.indexOf(token, this.pos);
    if (at >= 0) this.pos = at + token.length;
  }

  nextLine(): void {
    const nl = this.src.indexOf("\n", this.pos);
    this.pos = nl < 0 || nl >= this.limit ? this.limit : nl + 1;
  }
}

const LIST_MARKER = /^\s*([-+*]|\d{1,9}[.)])/;

function walk(tokens: Token[], loc: Locator, out: Block[]): void {
  const text = (t: string) => {
    if (t.trim() === "") return;
    out.push({ kind: "text", ...loc.find(t) });
  };
  for (const t of tokens) {
    switch (t.type) {
      case "heading":
      case "paragraph":
      case "text":
        text((t as Tokens.Heading | Tokens.Paragraph | Tokens.Text).text);
        break;
      case "checkbox":
        loc.skip(t.raw.trim());
        break;
      case "blockquote":
        walk((t as Tokens.Blockquote).tokens, loc, out);
        break;
      case "list":
        for (const item of (t as Tokens.List).items) {
          const marker = LIST_MARKER.exec(item.raw)?.[1];
          if (marker) loc.skip(marker);
          walk(item.tokens, loc, out);
        }
        break;
      case "table": {
        const table = t as Tokens.Table;
        const cell = (c: Tokens.TableCell) => {
          if (c.text.trim() === "") return;
          // marked unescapes `\|` in cell text.
          const found = loc.find(c.text);
          out.push({ kind: "text", ...(found.start === found.end && c.text.includes("|") ? loc.find(c.text.replaceAll("|", "\\|")) : found) });
        };
        table.header.forEach(cell);
        loc.nextLine(); // past the header row
        loc.nextLine(); // past the delimiter row
        for (const row of table.rows) {
          row.forEach(cell);
          loc.nextLine();
        }
        break;
      }
      case "code": {
        // As written, like md::code_block_ranges: fences included, and the first line's indentation when only
        // spaces or tabs precede the block on that line.
        const span = loc.find(t.raw);
        const lineStart = loc.src.lastIndexOf("\n", span.start - 1) + 1;
        if (/^[ \t]*$/.test(loc.src.slice(lineStart, span.start))) span.start = lineStart;
        out.push({ kind: "code", ...span });
        break;
      }
      // space, hr, html, def: no block (HTML blocks are skipped as in md::inline_runs).
    }
  }
}

/** The input's blocks in document order: paragraph-like runs ("text") and code blocks ("code"). */
export function sourceBlocks(md: string): Block[] {
  const tokens = lexMarkdown(md);
  const loc = new Locator(md);
  const out: Block[] = [];
  // Top-level raws are consecutive slices of the source: each top-level token bounds the search.
  const exact = tokens.map((t) => t.raw).join("") === md;
  let offset = 0;
  for (const t of tokens) {
    if (exact) {
      loc.pos = offset;
      loc.limit = offset + t.raw.length;
    }
    walk([t], loc, out);
    offset += t.raw.length;
  }
  return out;
}

// ---- Sentences ----

const WESTERN_END = ".!?";
const CJK_END = "。！？";
// After the end punctuation and still part of the sentence: closing quotes and brackets, Markdown emphasis.
const CLOSERS = "\"')]}*_~”’」』）》】";
// e.g., i.e. and etc. in any case; titles only capitalised and vs./cf. only lowercase, so "100 ms." or "st." end a sentence.
const ABBREVIATION = /(?:^|[^\p{L}\p{N}.])(?:[eE]\.[gG]|[iI]\.[eE]|[eE]tc|Mrs?|Ms|Dr|Prof|St|Jr|Sr|vs|cf)$/u;
// Like md::bare_urls: printable ASCII except < > ( ) [ ] " ' and backtick; trailing .,;:!? are not part of it.
const URL = /https?:\/\/(?:(?![<>()[\]"'`])[\x21-\x7e])+/g;
const CODE_SPAN = /(?<!`)(`+)(?!`)[\s\S]*?(?<!`)\1(?!`)/g;
const isSpace = (c: string | undefined) => c !== undefined && /\s/.test(c);

function protectedRanges(text: string, extra: Span[]): Span[] {
  const spans = [...extra];
  for (const m of text.matchAll(CODE_SPAN)) spans.push({ start: m.index, end: m.index + m[0].length });
  for (const m of text.matchAll(URL)) spans.push({ start: m.index, end: m.index + m[0].replace(/[.,;:!?]+$/, "").length });
  return spans;
}

/**
 * Sentence spans of `text`, trimmed, punctuation kept. Splits after . ! ? followed by whitespace or the end
 * and directly after 。！？; never inside inline code, URLs or `protect`, nor after e.g., i.e., etc., titles
 * (Dr., Mr.…) and vs./cf. Closing quotes, brackets and emphasis markers stay with their sentence.
 */
export function splitSentences(text: string, protect: Span[] = []): Span[] {
  const guarded = protectedRanges(text, protect);
  const isGuarded = (i: number) => guarded.some((r) => i >= r.start && i < r.end);
  const out: Span[] = [];
  let start = -1;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (start < 0) {
      if (isSpace(c)) continue;
      start = i;
    }
    if (!(WESTERN_END + CJK_END).includes(c) || isGuarded(i)) continue;
    let j = i + 1;
    let cjk = CJK_END.includes(c);
    while (j < text.length && (WESTERN_END + CJK_END).includes(text[j])) cjk ||= CJK_END.includes(text[j++]);
    while (j < text.length && CLOSERS.includes(text[j])) j++;
    if (!cjk) {
      if (j < text.length && !isSpace(text[j])) continue;
      if (c === "." && j === i + 1 && ABBREVIATION.test(text.slice(0, i))) continue;
    }
    out.push({ start, end: j });
    start = -1;
    i = j - 1;
  }
  if (start >= 0) out.push({ start, end: text.trimEnd().length });
  return out;
}

// ---- Pairing ----

export type Pairs = Record<Kind, Array<[number, number]> | null>;

/** Index pairs (source, output) per kind, by order; null for a kind whose counts differ. */
export function pairBlocks(source: { kind: Kind }[], output: { kind: Kind }[]): Pairs {
  const pairs = {} as Pairs;
  for (const kind of ["text", "code"] as const) {
    const a = source.flatMap((b, i) => (b.kind === kind ? [i] : []));
    const b = output.flatMap((o, i) => (o.kind === kind ? [i] : []));
    pairs[kind] = a.length === b.length ? a.map((i, n) => [i, b[n]]) : null;
  }
  return pairs;
}

/** Sentences paired by index, or null when the counts differ (or there are none). */
export function pairSentences(a: Span[], b: Span[]): Array<[Span, Span]> | null {
  return a.length > 0 && a.length === b.length ? a.map((s, i) => [s, b[i]]) : null;
}

// ---- Alignment ----

/** An output block as jump.ts reads it from the DOM: its text and the ranges inside code elements. */
export interface OutText {
  kind: Kind;
  text: string;
  protect?: Span[];
}

/** The sentence at `offset`: the last one starting at or before it (a gap belongs to the sentence before). */
function sentenceAt(spans: Span[], offset: number): number {
  let k = 0;
  spans.forEach((s, i) => {
    if (s.start <= offset) k = i;
  });
  return k;
}

function trimmed(text: string): Span {
  const start = text.length - text.trimStart().length;
  return { start, end: Math.max(start, text.trimEnd().length) };
}

/** The input Markdown aligned with the rendered output's blocks. Sentence splits are computed on first use. */
export class Alignment {
  readonly blocks: Block[];
  private readonly toOut = new Map<number, number>();
  private readonly toSrc = new Map<number, number>();
  private readonly sentences = new Map<number, Array<[Span, Span]> | null>();

  constructor(
    private readonly md: string,
    private readonly out: OutText[],
  ) {
    this.blocks = sourceBlocks(md);
    const pairs = pairBlocks(this.blocks, out);
    for (const [s, o] of [...(pairs.text ?? []), ...(pairs.code ?? [])]) {
      this.toOut.set(s, o);
      this.toSrc.set(o, s);
    }
  }

  /** Sentence pairs of source block `s` and output block `o`, in absolute source offsets / output text offsets. */
  private sentencePairs(s: number, o: number): Array<[Span, Span]> | null {
    if (!this.sentences.has(s)) {
      const b = this.blocks[s];
      const src = splitSentences(this.md.slice(b.start, b.end)).map((x) => ({ start: x.start + b.start, end: x.end + b.start }));
      this.sentences.set(s, pairSentences(src, splitSentences(this.out[o].text, this.out[o].protect)));
    }
    return this.sentences.get(s)!;
  }

  /** The input range for output block `o` at text offset `offset` (null: unknown, the whole block). */
  toInput(o: number, offset: number | null): Span | null {
    const s = this.toSrc.get(o);
    if (s === undefined) return null;
    const { start, end, kind } = this.blocks[s];
    if (kind === "code" || offset === null) return { start, end };
    const pairs = this.sentencePairs(s, o);
    if (!pairs) return { start, end };
    return pairs[sentenceAt(pairs.map((p) => p[1]), offset)][0];
  }

  /** The output block and the range in its text for input offset `offset`; null outside every paired block. */
  toOutput(offset: number): { block: number; span: Span } | null {
    const s = this.blocks.findIndex((b) => b.start <= offset && offset <= b.end);
    const o = s < 0 ? undefined : this.toOut.get(s);
    if (o === undefined) return null;
    const pairs = this.blocks[s].kind === "code" ? null : this.sentencePairs(s, o);
    if (!pairs) return { block: o, span: trimmed(this.out[o].text) };
    return { block: o, span: pairs[sentenceAt(pairs.map((p) => p[0]), offset)][1] };
  }
}
