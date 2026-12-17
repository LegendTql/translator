// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { copyPayloads, renderMarkdown } from "./render";

function dom(html: string): HTMLElement {
  const el = document.createElement("div");
  el.innerHTML = html;
  return el;
}

describe("renderMarkdown", () => {
  it("renders_gfm", () => {
    const md = "| a | b |\n|---|---|\n| 1 | 2 |\n\n```bash\ncargo test\n```\n\nline one\nline two";
    const el = dom(renderMarkdown(md));
    expect(el.querySelector("table")).not.toBeNull();
    expect(el.querySelectorAll("td")).toHaveLength(2);
    const code = el.querySelector("pre > code");
    expect(code?.textContent).toBe("cargo test\n");
    const p = [...el.querySelectorAll("p")].find((x) => x.textContent?.includes("line one"));
    expect(p?.querySelector("br")).not.toBeNull();
  });

  it("sanitizes_dangerous_html", () => {
    const md =
      '<script>alert(1)</script>\n\n<img src="x" onerror="alert(1)">\n\n[x](javascript:alert(1))\n\n' +
      '<form action="https://evil.example/x"><input name="q"><button formaction="https://evil.example/y">Go</button></form>';
    const html = renderMarkdown(md);
    const el = dom(html);
    // Positive check, so the test can't pass on empty output.
    const link = [...el.querySelectorAll("a")].find((a) => a.textContent === "x");
    expect(link).toBeDefined();
    expect(el.querySelector("script")).toBeNull();
    expect(el.querySelector("form, input, button, textarea, select")).toBeNull();
    expect(html).not.toContain("evil.example");
    expect(el.querySelector("[onerror]")).toBeNull();
    expect(html).not.toContain("onerror");
    for (const a of el.querySelectorAll("a")) {
      expect(a.getAttribute("href") ?? "").not.toMatch(/^\s*javascript:/i);
    }
    expect(html.toLowerCase()).not.toContain("javascript:");
  });

  it("remote_images_not_loaded", () => {
    const el = dom(renderMarkdown("![logo](https://x.y/a.png)"));
    expect(el.querySelector("img")).toBeNull();
    const a = el.querySelector("a");
    expect(a?.textContent).toBe("logo");
    expect(a?.getAttribute("href")).toBe("https://x.y/a.png");
  });

  it("image_without_alt_shows_src", () => {
    const el = dom(renderMarkdown("![](https://x.y/a.png)"));
    expect(el.querySelector("img")).toBeNull();
    expect(el.querySelector("a")?.textContent).toBe("https://x.y/a.png");
  });

  it("task_list_check_state_survives_as_text", () => {
    const el = dom(renderMarkdown("- [x] Tests pass\n- [ ] Docs\n"));
    expect(el.querySelector("input")).toBeNull();
    expect([...el.querySelectorAll("li")].map((li) => li.textContent)).toEqual(["☑ Tests pass", "☐ Docs"]);
  });

  it("loose_task_list_check_state_survives_as_text", () => {
    const el = dom(renderMarkdown("- [x] Done\n\n- [ ] Todo\n"));
    expect([...el.querySelectorAll("li")].map((li) => li.textContent?.trim())).toEqual(["☑ Done", "☐ Todo"]);
  });

  it("links_are_marked_external", () => {
    const el = dom(renderMarkdown("[site](https://example.com) and <https://b.example>"));
    const links = el.querySelectorAll("a");
    expect(links).toHaveLength(2);
    for (const a of links) expect(a.hasAttribute("data-external")).toBe(true);
  });
});

describe("copyPayloads", () => {
  it("copy_payloads", () => {
    const md = "## Title\n\n- `x` item\n";
    const p = copyPayloads(md);
    expect(p.markdown).toBe(md);
    expect(p.html).toBe(renderMarkdown(md));
  });

  it("copy_payloads_keep_task_state", () => {
    const { html } = copyPayloads("- [x] Tests pass\n- [ ] Docs\n");
    expect(html).toContain("☑ Tests pass");
    expect(html).toContain("☐ Docs");
    expect(html).not.toContain("<input");
  });
});

// The same cases as crates/core/tests/math.rs: the pane renders exactly what core protects.
const katexCount = (md: string) => dom(renderMarkdown(md)).querySelectorAll(".katex").length;

describe("formulas", () => {
  it("renders inline and display math", () => {
    const html = renderMarkdown("a $x^2$ b \\(y\\) c $$z$$ d \\[w\\]");
    expect(html).toContain('class="katex"');
    expect(html).toContain('class="katex-display"');
    const el = dom(html);
    expect(el.querySelectorAll(".katex")).toHaveLength(4);
    expect(el.querySelectorAll(".katex-display")).toHaveLength(2);
    // The delimiters are gone from the visible text.
    expect(el.querySelector("p")?.textContent).not.toContain("$");
  });

  it("prices stay text", () => {
    for (const md of ["It costs $5 and $10", "$ 5$", "5$ and $6", "echo $HOME and $PATH", "a $x $ b", "$x$5"]) {
      const el = dom(renderMarkdown(md));
      expect(el.querySelector(".katex"), md).toBeNull();
      expect(el.textContent?.trim(), md).toBe(md);
    }
  });

  it("escaped dollar is text", () => {
    const el = dom(renderMarkdown("\\$5 and $x$"));
    expect(el.querySelectorAll(".katex")).toHaveLength(1);
    expect(el.querySelector("p")?.firstChild?.textContent).toBe("$5 and ");
    expect(katexCount("$a\\$b$ c")).toBe(1);
    expect(katexCount("\\\\$x$")).toBe(1);
  });

  it("code is not math", () => {
    const el = dom(renderMarkdown("`$x$` and\n```\n$$a$$\n```"));
    expect(el.querySelector(".katex")).toBeNull();
    expect(el.querySelector("p > code")?.textContent).toBe("$x$");
    expect(el.querySelector("pre > code")?.textContent).toBe("$$a$$\n");
    expect(katexCount("    $$a$$\n")).toBe(0);
    expect(katexCount("$a `b` c$")).toBe(0);
    expect(katexCount("`$x` and $y$")).toBe(1);
  });

  it("display math spans lines, inline math stops at a blank line", () => {
    const el = dom(renderMarkdown("$$\na+b\n- 2ab\n$$"));
    expect(el.querySelectorAll(".katex-display")).toHaveLength(1);
    expect(el.querySelector("ul")).toBeNull();
    expect(katexCount("\\[\na\n\\]")).toBe(1);
    expect(katexCount("Then\n$$\na\n- b\n$$\nso")).toBe(1);
    expect(katexCount("$a\n\nb$")).toBe(0);
    expect(katexCount("$a\n  \nb$")).toBe(0);
    expect(katexCount("$a\nb$")).toBe(1);
  });

  it("unclosed delimiters are text", () => {
    for (const md of ["$$a", "\\(a", "\\[a", "$a", "$$", "$$$$", "a \\) b \\]"]) expect(katexCount(md), md).toBe(0);
  });

  it("formulas in a table cell, a list item and a blockquote render in place", () => {
    const md = "| a | b |\n|---|---|\n| $x_1$ | \\(y\\) |\n\n- item $z^2$\n\n> quote $$w$$\n";
    const el = dom(renderMarkdown(md));
    expect(el.querySelectorAll("td .katex")).toHaveLength(2);
    expect(el.querySelectorAll("li .katex")).toHaveLength(1);
    expect(el.querySelectorAll("blockquote .katex-display")).toHaveLength(1);
    expect(el.querySelectorAll("td")).toHaveLength(2);
  });

  it("emphasis cannot split a formula", () => {
    const el = dom(renderMarkdown("*see* $a_1 * b_2$ and $c * d$ *e*"));
    expect(el.querySelectorAll(".katex")).toHaveLength(2);
    expect([...el.querySelectorAll("em")].map((e) => e.textContent)).toEqual(["see", "e"]);
    expect(katexCount("_a $b_c$ d_")).toBe(1);
    expect(katexCount("*a $b*c$ d*")).toBe(1);
  });

  it("bad formula shows source", () => {
    const el = dom(renderMarkdown("$\\frac{$"));
    const code = el.querySelector("code.math-error");
    expect(code?.textContent).toBe("$\\frac{$");
    expect(el.querySelector(".katex-error")).toBeNull();
  });

  it("href is not trusted", () => {
    for (const tex of ["\\href{javascript:alert(1)}{x}", "\\url{javascript:alert(1)}", "\\htmlClass{x}{y}", "\\htmlData{onclick=alert(1)}{y}"]) {
      const html = renderMarkdown(`$${tex}$`);
      const el = dom(html);
      expect(el.querySelector("a[href], [onclick], script, [data-onclick]"), tex).toBeNull();
      expect(html.toLowerCase(), tex).not.toContain("javascript:");
      expect(el.querySelector(".katex, code.math-error"), tex).not.toBeNull();
    }
  });

  it("a macro bomb is cut off quickly", () => {
    const bomb = "\\def\\a{\\b\\b}\\def\\b{\\c\\c}\\def\\c{\\d\\d}\\def\\d{\\e\\e}\\def\\e{\\f\\f}\\def\\f{xxxxxxxxxx}" + "\\a".repeat(5000);
    expect(bomb.length).toBeGreaterThan(10_000);
    const loop = "\\def\\x{\\x\\x}\\x " + "y".repeat(10_000);
    const started = Date.now();
    for (const tex of [bomb, loop]) {
      const el = dom(renderMarkdown(`$${tex}$`));
      expect(el.querySelector("code.math-error")).not.toBeNull();
    }
    expect(Date.now() - started).toBeLessThan(3000);
  });

  it("macros don't leak from one formula to the next", () => {
    const el = dom(renderMarkdown("$\\gdef\\foo{X}\\foo$ and $\\foo$"));
    const shown = [...el.querySelectorAll(".katex-html")].map((x) => x.textContent);
    // An unknown command is shown as written, in KaTeX's error colour.
    expect(shown).toEqual(["X", "\\foo"]);
  });
});

describe("copyPayloads with formulas", () => {
  it("copy formatted uses MathML", () => {
    const { html } = copyPayloads("Let $x^2$ be\n\n$$\\frac{a}{b}$$\n");
    expect(html).toContain("<math");
    expect(html).toContain('encoding="application/x-tex"');
    expect(html).toContain("<semantics>");
    expect(html).not.toContain('class="katex-html"');
    const el = dom(html);
    expect(el.querySelectorAll("math")).toHaveLength(2);
    expect(el.querySelector("annotation")?.textContent).toBe("x^2");
    expect(el.querySelectorAll('math[display="block"]')).toHaveLength(1);
  });

  it("copy markdown keeps source", () => {
    const md = "Let $x^2$ be \\(y\\)\n\n$$\n\\frac{a}{b}\n$$\n";
    expect(copyPayloads(md).markdown).toBe(md);
  });
});

describe("formula edge cases", () => {
  it("emphasis cannot split a \\(…\\) formula", () => {
    let el = dom(renderMarkdown("*Let \\(A^*\\) be the adjoint* of A."));
    expect(el.querySelectorAll(".katex")).toHaveLength(1);
    expect(el.querySelectorAll("em")).toHaveLength(1);
    expect(el.querySelector("em .katex")).not.toBeNull();
    expect(el.querySelector("em")?.lastChild?.textContent).toBe(" be the adjoint");
    expect(el.querySelector("p")?.lastChild?.textContent).toBe(" of A.");

    el = dom(renderMarkdown("_see \\(x_{i}\\) here_"));
    expect(el.querySelectorAll(".katex")).toHaveLength(1);
    expect(el.querySelector("em .katex")).not.toBeNull();
    expect(el.querySelector("em")?.lastChild?.textContent).toBe(" here");

    expect(katexCount("**see \\[a*b\\] now** and *c*")).toBe(1);
  });

  it("escaped citation brackets are not math", () => {
    for (const md of ["Refs:\n\\[1\\] Smith 2020", "see \\[1, 2\\] and \\[3–5\\]", "\\[1-3, 7\\]", "\\[ 12 \\]"]) {
      const el = dom(renderMarkdown(md));
      expect(el.querySelector(".katex"), md).toBeNull();
    }
    expect(dom(renderMarkdown("Refs:\n\\[1\\] Smith 2020")).textContent).toContain("[1] Smith 2020");
    expect(katexCount("\\[1+2\\] and \\[x\\]")).toBe(2);
    expect(katexCount("\\(1, 2\\) and $$3$$")).toBe(2);
  });

  it("huge rules and kerns are capped at 20em", () => {
    for (const tex of ["\\rule{1000em}{1000em}", "a\\kern{1000em}b", "\\rule{50000pt}{1pt}"]) {
      const html = renderMarkdown(`$${tex}$`);
      const ems = [...html.matchAll(/(-?[\d.]+)em/g)].map((m) => Math.abs(parseFloat(m[1])));
      expect(ems.length, tex).toBeGreaterThan(0);
      expect(Math.max(...ems), tex).toBeLessThanOrEqual(20);
    }
  });
});
