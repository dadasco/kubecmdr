import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { compile } from "../experiments/gpui-pods/bundle.mjs";

test("the browser accepts only known modules and the generated binding", () => {
  const inputs = new Map([["./stream", "/assets/gpui-stream.js"]]);
  for (const source of [
    'import "lightningcss"',
    'import x from "stackback"',
    'export * from "other/node_modules/stackback"',
    'export { a } from "./unreviewed"',
    'import("../../node_modules/foo.js")',
    "import(variable)",
    'import("https://example.invalid/")',
    'function later() { return import("./stream") }',
  ])
    assert.throws(() => compile(source, inputs), /Unexpected .*import/, source);
  assert.match(
    compile('import {decode} from "./stream"; decode()', inputs),
    /from "\/assets\/gpui-stream.js"/,
  );
  assert.match(
    compile('import("/assets/gpui-pods.js")', inputs),
    /import\("\/assets\/gpui-pods.js"\)/,
  );
});

test("the production entry loads only content-addressed first-party assets", (t) => {
  // A sibling build keeps both the checked-in sources and dist untouched.
  mkdirSync("target", { recursive: true });
  const root = mkdtempSync(join(process.cwd(), "target", "gpui-modules-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const app = "experiments/gpui-pods/";
  for (const path of [
    ...[
      "stream.ts",
      "volumeWeb.ts",
      "webTransport.ts",
      "timestamp.ts",
      "port-side.svg",
    ].map((n) => "src/" + n),
    ...[
      "bundle.mjs",
      "live-web/start.ts",
      "live-web/index.html",
      "live-web/session.css",
      "web/screen.css",
    ].map((n) => app + n),
  ]) {
    const dest = join(root, path);
    mkdirSync(dirname(dest), { recursive: true });
    copyFileSync(path, dest);
  }
  execFileSync(process.execPath, [app + "bundle.mjs", "live"], { cwd: root });
  const dir = join(root, "dist/gpui");
  const pending = new Set(["index.html"]);
  const found = new Set();
  for (const path of pending) {
    const data = readFileSync(join(dir, path), "utf8");
    assert.doesNotMatch(data, /node_modules|__GPUI_[A-Z_]+__|\.ts["']/);
    if (path !== "index.html") {
      const hash = createHash("sha256").update(data).digest("hex").slice(0, 20);
      assert.equal(path, "assets/gpui-" + hash + "." + path.split(".").pop());
      found.add(path.slice("assets/".length));
    }
    for (const [, url] of data.matchAll(/["']\/(assets\/gpui-[^"']+)["']/g))
      if (url !== "assets/gpui-pods.js") pending.add(url);
  }
  assert.equal(found.size, 8);
  assert.deepEqual(found, new Set(readdirSync(join(dir, "assets"))));
});
