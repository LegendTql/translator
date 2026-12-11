// The frameless window: Tauri window flags, the exact window permissions, and window-state persistence.
/// <reference types="vite/client" />
import confText from "../../src-tauri/tauri.conf.json?raw";
import capsText from "../../src-tauri/capabilities/default.json?raw";
import mainRs from "../../src-tauri/src/main.rs?raw";
import { describe, expect, it } from "vitest";

const conf = JSON.parse(confText);
const caps = JSON.parse(capsText);

describe("tauri window config", () => {
  it("the main window is frameless, transparent and without the native shadow", () => {
    const [win] = conf.app.windows;
    expect(conf.app.windows).toHaveLength(1);
    expect(win).toMatchObject({ label: "main", decorations: false, transparent: true, shadow: false });
  });

  it("pictures need no blob: URLs: images come only from the app and data: URLs", () => {
    const csp: string = conf.app.security.csp;
    expect(csp.split(";").map((d) => d.trim())).toContain("img-src 'self' data:");
    expect(csp).not.toContain("blob:");
  });

  it("keeps the size, minimum size, title and new-window denial", () => {
    expect(conf.app.windows[0]).toMatchObject({
      title: "Translator",
      width: 1000,
      height: 600,
      minWidth: 640,
      minHeight: 380,
      onNewWindow: { action: "deny" },
    });
    // Transparency on Windows needs no private-API flag (that is macOS only).
    expect(conf.app.macOSPrivateApi).toBeUndefined();
  });

  it("capabilities add exactly the window permissions the frameless chrome needs", () => {
    const perms: string[] = caps.permissions;
    expect(perms.filter((p) => p.startsWith("core:window:")).sort()).toEqual([
      "core:window:allow-close",
      "core:window:allow-minimize",
      "core:window:allow-start-dragging",
      "core:window:allow-start-resize-dragging",
    ]);
    // Double-click maximise goes through the drag script's internal toggle, which core:default allows.
    expect(perms).not.toContain("core:window:allow-toggle-maximize");
    // Everything else is unchanged.
    expect(perms.filter((p) => !p.startsWith("core:window:"))).toEqual([
      "core:default",
      "clipboard-manager:allow-write-text",
      "clipboard-manager:allow-write-html",
      "opener:allow-open-url",
      "opener:allow-default-urls",
    ]);
  });

  it("window-state does not restore decorations (a saved `decorated: true` would bring the frame back)", () => {
    const builder = mainRs.match(/tauri_plugin_window_state::Builder[\s\S]*?\.build\(\)/)?.[0] ?? "";
    expect(builder).toMatch(/with_state_flags\(\s*StateFlags::all\(\)\s*&\s*!StateFlags::DECORATIONS\s*\)/);
  });
});
