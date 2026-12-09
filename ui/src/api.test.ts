import { beforeEach, describe, expect, it, vi } from "vitest";

const order: string[] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: vi.fn(async (t: string) => void order.push(`write:${t}`)),
  writeHtml: vi.fn(async (_h: string, t: string) => void order.push(`write:${t}`)),
}));
vi.mock("./clipboard", async (orig) => {
  const real = await orig<typeof import("./clipboard")>();
  return { ...real, noteWritten: vi.fn((t: string) => (order.push(`note:${t}`), real.noteWritten(t))) };
});

import { copyFormatted, copyMarkdown } from "./api";
import { acceptClip } from "./clipboard";

beforeEach(() => (order.length = 0));

describe("own clipboard writes", () => {
  it("copyMarkdown notes the text before writing it, so the echo is rejected", async () => {
    await copyMarkdown("a\nb");
    expect(order).toEqual(["note:a\nb", "write:a\nb"]);
    expect(acceptClip("a\r\nb", { focused: false, input: "" })).toBe(false);
  });
  it("copyFormatted notes the Markdown before writing, so the echo is rejected", async () => {
    await copyFormatted("<p>c</p>", "c\nd");
    expect(order).toEqual(["note:c\nd", "write:c\nd"]);
    expect(acceptClip("c\r\nd", { focused: false, input: "" })).toBe(false);
  });
});
