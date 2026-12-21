import { defineConfig } from "vitest/config";
import { runtimeScope } from "./vite.config.runtime";

export default defineConfig({
  plugins: [runtimeScope()],
  test: { environment: "jsdom" },
});
