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
