import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  server: { proxy: { "/api": "http://localhost:8000", "/mcp": "http://localhost:8000" } },
  test: {
    environment: "jsdom",
    globalSetup: ["./src/test/builtCss.ts"],
    setupFiles: ["./src/test/setup.ts"],
    css: false,
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,tsx}"],
      exclude: ["src/**/*.test.{ts,tsx}", "src/test/**"],
      // A floor, not a target: coverage was about 85% statements when this was set.
      thresholds: { statements: 80, branches: 75, functions: 75, lines: 80 },
    },
  },
});
