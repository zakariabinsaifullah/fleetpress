import path from "node:path";
import process from "node:process";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

import tauriConfig from "./src-tauri/tauri.conf.json" with { type: "json" };

const host = process.env.TAURI_DEV_HOST;

// The dev server sends the dev Content Security Policy from tauri.conf.json, so the app
// runs under a CSP in development too. It differs from the production policy only by
// what Vite needs: its inline React-refresh script and the hot-reload websocket.
const devCsp = Object.entries(tauriConfig.app.security.devCsp)
  .map(([directive, value]) => `${directive} ${value}`)
  .join("; ");

// https://vite.dev/config/
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: { "@": path.resolve(import.meta.dirname, "./src") },
  },

  // Vite options tailored for Tauri development.
  // 1. Do not hide Rust errors.
  clearScreen: false,
  // 2. Tauri expects a fixed port; fail if it is taken. FleetPress uses 1431 rather than
  //    Tauri's default 1420, so it can run next to other Tauri apps in development.
  //    The same port is in `devUrl` and `devCsp` in src-tauri/tauri.conf.json.
  server: {
    port: 1431,
    strictPort: true,
    host: host || false,
    headers: { "Content-Security-Policy": devCsp },
    hmr: host ? { protocol: "ws", host, port: 1432 } : undefined,
    // 3. Do not watch the Rust side.
    watch: { ignored: ["**/src-tauri/**", "**/target/**"] },
  },

  test: {
    environment: "node",
    include: ["src/**/*.test.ts"],
  },
});
