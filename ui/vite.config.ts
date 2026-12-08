import { defineConfig } from "vite";

// Tauri expects a fixed dev-server port (tauri.conf.json `build.devUrl`).
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022" },
});
