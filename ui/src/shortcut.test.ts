import { describe, expect, it } from "vitest";
import { shortcutFromKey } from "./shortcut";

const k = (code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) =>
  shortcutFromKey({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

describe("shortcutFromKey", () => {
  it("formats letters, digits and function keys with fixed modifier order", () => {
    expect(k("KeyG", { ctrlKey: true })).toBe("Ctrl+G");
    expect(k("Digit5", { shiftKey: true, altKey: true, ctrlKey: true })).toBe("Ctrl+Alt+Shift+5");
    expect(k("F7", { altKey: true })).toBe("Alt+F7");
  });
  it("needs Ctrl or Alt", () => {
    expect(k("KeyA", { shiftKey: true })).toBeNull();
    expect(k("KeyA")).toBeNull();
  });
  it("ignores modifiers alone and unsupported keys", () => {
    expect(k("ControlLeft", { ctrlKey: true })).toBeNull();
    expect(k("Space", { ctrlKey: true })).toBeNull();
    expect(k("F13", { ctrlKey: true })).toBeNull();
  });
  it("rejects anything with the Windows key", () => {
    expect(k("KeyG", { ctrlKey: true, metaKey: true })).toBeNull();
  });
});
