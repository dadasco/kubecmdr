import { build } from "vite";
import { resolve } from "node:path";
await build({
  configFile: resolve("../../vite.config.ts"),
  root: resolve("live-web"),
  mode: "web",
  build: {
    outDir: resolve("../../dist/gpui"),
    emptyOutDir: true,
    rollupOptions: {
      output: {
        entryFileNames: "assets/gpui-[hash].js",
        chunkFileNames: "assets/gpui-[hash].js",
        assetFileNames: "assets/gpui-[hash][extname]",
      },
    },
  },
});
