import { build } from "vite";
import react from "@vitejs/plugin-react";
import { resolve } from "node:path";
await build({
  configFile: false,
  root: import.meta.dirname,
  base: "./",
  mode: "web",
  plugins: [
    react(),
    {
      name: "fixture-without-spies",
      resolveId(id) {
        if (id === "vitest") return "\0no-spies";
      },
      load(id) {
        if (id === "\0no-spies") return "export const vi={fn:f=>f??(()=>{})}";
      },
    },
  ],
  build: {
    outDir: resolve(process.env.CARGO_TARGET_DIR || "target", "pods-ref"),
    emptyOutDir: true,
    target: "safari16",
  },
});
