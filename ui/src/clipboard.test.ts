import { describe, expect, it } from "vitest";
import { acceptClip, noteWritten } from "./clipboard";

describe("acceptClip", () => {
  it("rejects while the window is focused", () => {
    expect(acceptClip("hello", { focused: true, input: "" })).toBe(false);
  });
  it("rejects the text this app just wrote, after \\r\\n becomes \\n", () => {
    noteWritten("a\nb");
    expect(acceptClip("a\r\nb", { focused: false, input: "" })).toBe(false);
  });
  it("rejects text equal to the input", () => {
    expect(acceptClip("same\r\ntext", { focused: false, input: "same\ntext" })).toBe(false);
  });
  it("accepts anything else", () => {
    noteWritten("something else");
    expect(acceptClip("fresh text", { focused: false, input: "old" })).toBe(true);
  });
});
