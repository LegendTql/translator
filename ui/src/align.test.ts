// Quick jump alignment (spec §8): source blocks from the input Markdown, sentence splitting and pairing.
import { describe, expect, it } from "vitest";
import { Alignment, pairBlocks, pairSentences, sourceBlocks, splitSentences, type Kind, type Span } from "./align";

const slices = (md: string, kind: Kind = "text") =>
  sourceBlocks(md)
    .filter((b) => b.kind === kind)
    .map((b) => md.slice(b.start, b.end));
const parts = (text: string, protect?: Span[]) => splitSentences(text, protect).map((s) => text.slice(s.start, s.end));

describe("sourceBlocks", () => {
  // The same samples as crates/core/tests/md.rs (inline_runs, code_block_ranges).
  it("paragraph and heading", () => {
    expect(slices("## Summary\n\nFixed **the** bug.")).toEqual(["Summary", "Fixed **the** bug."]);
  });

  it("tight list items, a task item and a nested item", () => {
    expect(slices("- one\n- [x] two\n  - nested")).toEqual(["one", "two", "nested"]);
  });

  it("table cells in row order", () => {
    expect(slices("| a | b |\n|---|---|\n| 1 | 2 |")).toEqual(["a", "b", "1", "2"]);
  });

  it("code blocks are their own kind, as written", () => {
    const md = "```rust\nlet a = 1;\n```\n\n    indented code\n\n- ```\n  in list\n  ```\n";
    expect(slices(md)).toEqual([]);
    expect(slices(md, "code")).toEqual(["```rust\nlet a = 1;\n```", "    indented code", "```\n  in list\n  ```"]);
  });

  it("a quote and a list item keep their continuation lines", () => {
    expect(slices("> line one\n> line two")).toEqual(["line one\n> line two"]);
    expect(slices("- first line\n  second line")).toEqual(["first line\n  second line"]);
  });

  it("CJK runs", () => {
    expect(slices("# 标题\n\n- 第一项\n- 第二项 `代码`")).toEqual(["标题", "第一项", "第二项 `代码`"]);
  });

  it("loose list paragraphs, a setext heading and blocks in document order", () => {
    const md = "Title\n===\n\n- a\n\n  b\n- c\n\n```\nx\n```\n\nend";
    expect(sourceBlocks(md).map((b) => [b.kind, md.slice(b.start, b.end)])).toEqual([
      ["text", "Title"],
      ["text", "a"],
      ["text", "b"],
      ["text", "c"],
      ["code", "```\nx\n```"],
      ["text", "end"],
    ]);
  });

  it("finds the text, not the same characters in the block syntax", () => {
    expect(slices("1. 1\n2. 2")).toEqual(["1", "2"]);
    const md = "| a | b |\n|---|---|\n| - | x |";
    const blocks = sourceBlocks(md);
    expect(md.slice(blocks[2].start, blocks[2].end)).toBe("-");
    expect(blocks[2].start).toBe(md.lastIndexOf("| -") + 2);
  });

  it("empty cells and blank items are skipped, as in the output", () => {
    expect(slices("| a | |\n|---|---|\n| 1 |")).toEqual(["a", "1"]);
  });
});

describe("splitSentences", () => {
  it("splits after . ! ? before whitespace and after 。！？ directly, keeping the punctuation", () => {
    expect(parts("One. Two! Three?  Four")).toEqual(["One.", "Two!", "Three?", "Four"]);
    expect(parts("第一句。第二句！第三句？第四")).toEqual(["第一句。", "第二句！", "第三句？", "第四"]);
    expect(parts("Mixed. 中文。End.")).toEqual(["Mixed.", "中文。", "End."]);
  });

  it("does not split inside inline code or URLs", () => {
    expect(parts("Run `a.b. c` now. Next")).toEqual(["Run `a.b. c` now.", "Next"]);
    expect(parts("Use `x.y` here. Then")).toEqual(["Use `x.y` here.", "Then"]);
    expect(parts("See https://a.b/c.d?e=f. Done")).toEqual(["See https://a.b/c.d?e=f.", "Done"]);
    expect(parts("打开 https://a.b/c。然后")).toEqual(["打开 https://a.b/c。", "然后"]);
  });

  it("does not split after common abbreviations or inside decimals", () => {
    expect(parts("Use e.g. this, i.e. that, etc. and 3.5 apples. Next.")).toEqual(["Use e.g. this, i.e. that, etc. and 3.5 apples.", "Next."]);
  });

  it("units and lowercase words are not abbreviations; titles are only when capitalised", () => {
    expect(parts("The timeout is 100 ms. Then retry.")).toEqual(["The timeout is 100 ms.", "Then retry."]);
    expect(parts("Go to st. Then stop.")).toEqual(["Go to st.", "Then stop."]);
    expect(parts("Ask Dr. Smith and Mr. Li, cf. the notes vs. the code. Done.")).toEqual(["Ask Dr. Smith and Mr. Li, cf. the notes vs. the code.", "Done."]);
    expect(parts("E.g. this. Next")).toEqual(["E.g. this.", "Next"]);
  });

  it("closing quotes, brackets and emphasis stay with their sentence", () => {
    expect(parts('**Bold.** Next "Quote." Done')).toEqual(["**Bold.**", 'Next "Quote."', "Done"]);
    expect(parts("他说：“好。”然后走了。")).toEqual(["他说：“好。”", "然后走了。"]);
  });

  it("extra protected ranges (the output's code elements) are not split", () => {
    const text = "Call a. b now. Next";
    expect(parts(text, [{ start: 5, end: 9 }])).toEqual(["Call a. b now.", "Next"]);
  });

  it("blank text has no sentences; offsets are into the given text", () => {
    expect(splitSentences("   \n ")).toEqual([]);
    expect(splitSentences("  A. B ")).toEqual([
      { start: 2, end: 4 },
      { start: 5, end: 6 },
    ]);
  });
});

describe("pairing", () => {
  it("pairBlocks pairs each kind by order and gives null for a kind whose counts differ", () => {
    const src = [{ kind: "text" }, { kind: "code" }, { kind: "text" }] as { kind: Kind }[];
    expect(pairBlocks(src, [{ kind: "text" }, { kind: "text" }, { kind: "code" }])).toEqual({
      text: [
        [0, 0],
        [2, 1],
      ],
      code: [[1, 2]],
    });
    expect(pairBlocks(src, [{ kind: "text" }, { kind: "code" }])).toEqual({ text: null, code: [[1, 1]] });
  });

  it("pairSentences pairs by index only when the counts are equal", () => {
    const a = [{ start: 0, end: 2 }, { start: 3, end: 5 }];
    const b = [{ start: 0, end: 4 }, { start: 5, end: 9 }];
    expect(pairSentences(a, b)).toEqual([
      [a[0], b[0]],
      [a[1], b[1]],
    ]);
    expect(pairSentences(a, b.slice(1))).toBeNull();
    expect(pairSentences([], [])).toBeNull();
  });
});

describe("Alignment", () => {
  const md = "First one. Second one.\n\n```\ncode\n```\n\nOnly block.";
  const out = [
    { kind: "text" as Kind, text: "Erste. Zweite." },
    { kind: "code" as Kind, text: "code\n" },
    { kind: "text" as Kind, text: "Eins. Zwei." },
  ];
  const a = new Alignment(md, out);
  const src = (s: Span | null) => (s ? md.slice(s.start, s.end) : null);

  it("output → input: the paired sentence, or the whole block when counts differ", () => {
    expect(src(a.toInput(0, "Erste. Zw".length))).toBe("Second one.");
    expect(src(a.toInput(0, 0))).toBe("First one.");
    // Between sentences: the one before.
    expect(src(a.toInput(0, "Erste.".length))).toBe("First one.");
    expect(src(a.toInput(1, 2))).toBe("```\ncode\n```");
    expect(src(a.toInput(2, 0))).toBe("Only block.");
    // Unknown offset (no caret API): the whole block.
    expect(src(a.toInput(0, null))).toBe("First one. Second one.");
  });

  it("input → output: the paired sentence, the whole block, or null between blocks", () => {
    expect(a.toOutput(md.indexOf("Second"))).toEqual({ block: 0, span: { start: 7, end: 14 } });
    expect(a.toOutput(md.indexOf("code"))).toEqual({ block: 1, span: { start: 0, end: 4 } });
    expect(a.toOutput(md.indexOf("Only") + 2)).toEqual({ block: 2, span: { start: 0, end: 11 } });
    expect(a.toOutput(md.indexOf("\n\n"))).toEqual({ block: 0, span: { start: 7, end: 14 } });
    expect(a.toOutput(md.indexOf("\n\n") + 1)).toBeNull();
  });

  it("a kind whose block counts differ has no jump; the other kind still works", () => {
    const b = new Alignment(md, out.slice(0, 2));
    expect(b.toInput(0, 0)).toBeNull();
    expect(b.toOutput(0)).toBeNull();
    expect(src(b.toInput(1, 0))).toBe("```\ncode\n```");
  });
});
