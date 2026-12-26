import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { runtimeScope } from "./vite.config.runtime";

export default defineConfig(({ mode }) => {
  const target = mode === "web" ? "web" : "desktop";
  return {
    plugins: [
      react(),
      runtimeScope(),
    ],
    publicDir: false,
    resolve: {
      alias: { "#adapter": fileURLToPath(new URL("./src/" + target + ".ts", import.meta.url)) },
    },
    build: {
      outDir: "dist/" + target,
      target: "safari16",
      // Both hosts restrict images to same-origin URLs.
      assetsInlineLimit: (file) => file.endsWith("port-side.svg") ? false : undefined,
    },
    server: { strictPort: true },
    test: { environment: "jsdom" },
  };
});
