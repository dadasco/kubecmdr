import { defineConfig, type Plugin } from "vite";
import policy from "./policy/dependencies.json";

const developmentOnly = new Set(
  Object.entries(policy.approvals)
    .filter(
      ([id, grant]) =>
        id.startsWith("pkg:npm/") &&
        "scope" in grant &&
        grant.scope === "npm-dev",
    )
    .map(([id]) =>
      decodeURIComponent(id.slice("pkg:npm/".length, id.lastIndexOf("@"))),
    ),
);

export function runtimeScope(): Plugin {
  return {
    name: "kubecmdr-runtime-scope",
    apply: "build",
    enforce: "pre",
    transform(_code, id) {
      const path = id.replaceAll("\\", "/").split(/[?#]/, 1)[0];
      for (const [, name] of path.matchAll(
        /(?:^|\/)node_modules\/((?:@[^/]+\/)?[^/]+)/g,
      )) {
        if (developmentOnly.has(name))
          this.error(
            "Development-only dependency in application build: " + name,
          );
      }
    },
  };
}

// GPUI uses this config directly so its browser bridge never loads JSX tooling.
export default defineConfig({
  plugins: [runtimeScope()],
  publicDir: false,
  build: {
    target: "safari16",
    assetsInlineLimit: (file) =>
      file.endsWith("port-side.svg") ? false : undefined,
  },
});
