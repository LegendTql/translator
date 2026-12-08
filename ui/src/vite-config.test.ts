// The CSP (default-src 'self') blocks data: fonts, so the build must never inline them.
import { describe, expect, it } from "vitest";
import config from "../vite.config";

describe("vite config", () => {
  it("never inlines fonts as data: URIs", () => {
    const limit = config.build?.assetsInlineLimit;
    expect(typeof limit).toBe("function");
    const inline = limit as (file: string, content: unknown) => boolean | undefined;
    for (const f of ["a/inter-latin-400-normal.woff2", "a/inter-vietnamese-400-normal.woff", "a/x.ttf", "a/x.otf"]) {
      expect(inline(f, new Uint8Array(100)), f).toBe(false);
    }
    expect(inline("a/logo.svg", new Uint8Array(100))).toBeUndefined();
  });
});
