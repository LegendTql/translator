// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { showToast } from "./toast";

const toast = () => document.getElementById("toast") as HTMLElement;

describe("toast", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    document.body.innerHTML = '<div id="toast" hidden></div>';
  });
  afterEach(() => vi.useRealTimers());

  it("shows the text, then hides after 2000 ms", () => {
    showToast("a");
    expect(toast().hidden).toBe(false);
    expect(toast().textContent).toBe("a");
    vi.advanceTimersByTime(1999);
    expect(toast().hidden).toBe(false);
    vi.advanceTimersByTime(1);
    expect(toast().hidden).toBe(true);
  });

  it("a second toast resets the timer", () => {
    showToast("a");
    vi.advanceTimersByTime(1500);
    showToast("b");
    vi.advanceTimersByTime(1500);
    expect(toast().hidden).toBe(false);
    expect(toast().textContent).toBe("b");
    vi.advanceTimersByTime(500);
    expect(toast().hidden).toBe(true);
  });

  it("does nothing without #toast", () => {
    document.body.innerHTML = "";
    expect(() => showToast("a")).not.toThrow();
  });
});
