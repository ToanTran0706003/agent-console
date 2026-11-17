import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  server: { port: 1420, strictPort: true },
  clearScreen: false,
  // `css.include`: CSS is otherwise replaced by "" in tests; a test that reads a stylesheet's text (a11y.test.tsx) asks for `?raw`.
  test: { environment: "jsdom", testTimeout: 15000, setupFiles: ["src/test/setup.ts"], globals: false, css: { include: [/\.css\?raw$/] } },
});
