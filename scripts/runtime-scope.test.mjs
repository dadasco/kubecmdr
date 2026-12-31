import test from "node:test";
import assert from "node:assert/strict";
import { build } from "vite";

// Only the GPUI browser is bundled. Exercise the same production guard for
// each mode and both direct and nested tool imports.
const configFile = "vite.config.runtime.ts";
for (const mode of ["web", "desktop", "gpui"])
  test(
    mode + " build rejects a tool imported directly into the app",
    async () => {
      const id =
        mode === "web"
          ? "/virtual/node_modules/lightningcss/index.js"
          : "/virtual/node_modules/nested/node_modules/@tauri-apps/cli-linux-x64-gnu/index.js?raw";
      await assert.rejects(
        build({
          mode,
          configFile,
          logLevel: "silent",
          plugins: [
            {
              name: "scope-fixture",
              enforce: "pre",
              resolveId(source) {
                if (source === "scope-fixture") return id;
              },
              load(source) {
                if (source === id) return "console.log('tool')";
              },
            },
          ],
          build: { write: false, rolldownOptions: { input: "scope-fixture" } },
        }),
        /Development-only dependency.*(lightningcss|@tauri-apps)/,
      );
    },
  );

for (const mode of ["web", "desktop", "gpui"])
  test(
    mode + " build rejects the installed stackback test helper",
    async () => {
      await assert.rejects(
        build({
          mode,
          configFile,
          logLevel: "silent",
          build: {
            write: false,
            rolldownOptions: { input: "node_modules/stackback/index.js" },
          },
        }),
        /Development-only dependency.*stackback/,
      );
    },
  );

test("GPUI builds without the React client or its separate model module", async () => {
  const built = await build({
    configFile,
    mode: "gpui",
    root: "experiments/gpui-pods/live-web",
    logLevel: "silent",
    build: { write: false },
  });
  const chunks = built.output.filter((file) => file.type === "chunk");
  assert.ok(chunks.length > 0);
  for (const chunk of chunks) {
    assert.doesNotMatch(chunk.code, /__GPUI_[A-Z_]+__/);
    assert.doesNotMatch(
      chunk.moduleIds.join("\n").replaceAll("\\", "/"),
      /node_modules\/(react|react-dom|lucide-react)\/|\/src\/wasm\.ts|\/crates\/wasm\/pkg\//,
    );
  }
  assert.ok(!built.output.some((file) => file.fileName.endsWith(".wasm")));
});
