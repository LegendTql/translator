/// <reference types="vitest/config" />
import { defineConfig } from "vite";

// Tauri expects a fixed dev-server port (tauri.conf.json `build.devUrl`).
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "es2022",
    // The CSP (default-src 'self') blocks data: fonts: always emit fonts as files. Other assets use the default.
    assetsInlineLimit: (file) => (/\.(woff2?|ttf|otf|eot)$/i.test(file) ? false : undefined),
  },
  // Tests read styles.css as text (`?raw`); vitest returns other CSS as empty.
  test: { css: { include: [/\/src\/styles\.css/] } },
});
