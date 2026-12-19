import { build } from "vite";
import { resolve } from "node:path";
const features = new Set(process.argv[2]?.split(","));
if (!features.has("live")) throw Error("Run build-live.sh web");
const enabled = (name) => JSON.stringify(features.has(name));

await build({
  configFile: resolve("../../vite.config.runtime.ts"),
  root: resolve("live-web"),
  mode: "gpui",
  define: {
    __GPUI_VOLUME_BROWSER__: enabled("volume-browser"),
    __GPUI_PORT_FORWARDS__: enabled("port-forwards"),
    __GPUI_POD_FILES__: enabled("pod-files"),
    __GPUI_POD_SHELLS__: enabled("pod-shells"),
    __GPUI_WORKLOAD_ACTIONS__: enabled("workload-actions"),
    __GPUI_YAML_EDITS__: enabled("yaml-edits"),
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
