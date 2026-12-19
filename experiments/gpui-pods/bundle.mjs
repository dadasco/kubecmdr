import { build } from "vite";
import { resolve } from "node:path";
await build({
  configFile: resolve("../../vite.config.runtime.ts"),
  root: resolve("live-web"),
  mode: "gpui",
  define: {
    __GPUI_VOLUME_BROWSER__: JSON.stringify(
      process.env.GPUI_VOLUME_BROWSER === "1",
    ),
    __GPUI_PORT_FORWARDS__: JSON.stringify(
      process.env.GPUI_PORT_FORWARDS === "1",
    ),
    __GPUI_POD_FILES__: JSON.stringify(process.env.GPUI_POD_FILES === "1"),
    __GPUI_POD_SHELLS__: JSON.stringify(process.env.GPUI_POD_SHELLS === "1"),
    __GPUI_WORKLOAD_ACTIONS__: JSON.stringify(
      process.env.GPUI_WORKLOAD_ACTIONS === "1",
    ),
    __GPUI_YAML_EDITS__: JSON.stringify(process.env.GPUI_YAML_EDITS === "1"),
  },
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
