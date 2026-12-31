import { spawnSync } from "node:child_process";
import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  mkdtempSync,
  writeFileSync,
  rmSync,
  symlinkSync,
  readFileSync,
} from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import {
  verifyInputs,
  requireCiContext,
  matchBrowserUnits,
  checkInventory,
  ciDecision,
} from "./gpui-ci.mjs";

test("the alternate profile requires an independent base and cannot prepare a release", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "gpui-check-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const ci = {
    hosted: "local",
    policyPath: resolve("policy/dependencies.json"),
    candidate: dir,
    ref: "branch",
  };
  requireCiContext(ci);
  for (const patch of [
    { hosted: "" },
    { prepare: true },
    { desktop: "payload" },
    { candidate: process.cwd() },
    { policyPath: "package.json" },
    { ref: "tag" },
  ])
    assert.throws(() => requireCiContext({ ...ci, ...patch }));
  const ciOnly = JSON.parse(readFileSync("policy/gpui-intake/ci.json", "utf8"));
  assert.equal(ciOnly.scope, "hosted-ci-only");
  ciDecision();
  for (const patch of [
    { scope: "pending" },
    { scope: "distribution" },
    { inputs: {} },
    { graphs: {} },
    { candidate: "another" },
  ])
    assert.throws(() => ciDecision({ ...ciOnly, ...patch }), /scope/);
});

test("only independent PR checks accept the complete 0.3.4 transition", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "gpui-version-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const { inputs } = JSON.parse(readFileSync("policy/gpui-intake/hosted.json"));
  const pr = {
    GITHUB_ACTIONS: "true",
    GITHUB_EVENT_NAME: "pull_request",
    GITHUB_REF_TYPE: "branch",
  };
  const verify = () => verifyInputs(dir, inputs, pr);
  for (const name of Object.keys(inputs)) {
    const file = join(dir, name);
    mkdirSync(join(file, ".."), { recursive: true });
    // Recreate the LF checkout used by hosted Linux, including on Windows.
    writeFileSync(file, readFileSync(name, "utf8").replaceAll("\r\n", "\n"));
  }
  verify();
  for (const name of [
    "package.json",
    "package-lock.json",
    "src-tauri/Cargo.toml",
    "Cargo.lock",
  ]) {
    const file = join(dir, name);
    const text = readFileSync(file, "utf8");
    writeFileSync(
      file,
      name.endsWith(".json")
        ? text.replaceAll('"version": "0.3.3"', '"version": "0.3.4"')
        : text.replace(
            'name = "kubecmdr-desktop"\nversion = "0.3.3"',
            'name = "kubecmdr-desktop"\nversion = "0.3.4"',
          ),
    );
    if (name !== "Cargo.lock") assert.throws(verify, /input changed/);
  }
  verify();
  verifyInputs(dir, undefined, {});
  for (const env of [
    {},
    { ...pr, GITHUB_REF_TYPE: "tag" },
    { ...pr, GITHUB_EVENT_NAME: "push" },
    { ...pr, GITHUB_EVENT_NAME: "schedule" },
  ])
    assert.throws(() => verifyInputs(dir, inputs, env), /input changed/);
  assert.throws(
    () => verifyInputs(dir, { ...inputs, Dockerfile: "changed" }, pr),
    /input changed/,
  );
  writeFileSync(join(dir, "Dockerfile"), "unreviewed");
  assert.throws(verify, /input changed/);
});

test("input checks reject missing or changed dependencies", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "gpui-input-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "input");
  const inputs = { input: createHash("sha256").update("ok").digest("hex") };
  assert.throws(() => verifyInputs(dir, inputs));
  writeFileSync(file, "ok");
  verifyInputs(dir, inputs);
  writeFileSync(file, "stale");
  assert.throws(() => verifyInputs(dir, inputs));
});

test("hosted GPUI rejects linked inputs even with the approved digest", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "gpui-links-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const source = join(dir, "source");
  mkdirSync(source);
  const file = join(source, "input");
  writeFileSync(file, "ok");
  const digest = createHash("sha256").update("ok").digest("hex");
  verifyInputs(dir, { "source/input": digest });

  symlinkSync(file, join(dir, "link"), "file");
  symlinkSync(source, join(dir, "alias"), "junction");
  for (const name of ["link", "alias/input"]) {
    assert.equal(readFileSync(join(dir, name), "utf8"), "ok");
    assert.throws(() => verifyInputs(dir, { [name]: digest }), {
      message: "GPUI CI input changed: " + name,
    });
  }
});

test("all normal and build identities and their feature sets must match the browser trace", () => {
  const graph =
    "gpui-pods v0.1.0 (/build) features=live\nfoo v0.1.0 features=one,two\nfoo v0.1.0 features=one,two (*)\n";
  const root = {
    name: "gpui-pods",
    version: "0.1.0",
    features: ["live"],
    kind: "bin",
  };
  const lib = {
    name: "foo",
    version: "0.1.0",
    features: ["one", "two"],
    kind: "lib",
  };
  const scripts = new Set(["foo v0.1.0"]);
  const build = { ...lib, kind: "custom-build" };
  matchBrowserUnits(graph, [root, lib], new Set());
  matchBrowserUnits(graph, [root, lib, build], scripts);
  assert.throws(
    () => matchBrowserUnits(graph, [root, lib], scripts),
    /Missing GPUI build script/,
  );
  assert.throws(
    () => matchBrowserUnits(graph, [root, lib, build], new Set()),
    /Unexpected GPUI build script/,
  );
  for (const units of [
    [root],
    [root, lib, { ...lib, name: "other" }],
    [root, { ...lib, features: [] }],
    [root, { ...lib, kind: "example" }],
    [root, { ...lib, kind: "bin" }],
    [root, { ...lib, kind: "custom-build" }],
  ])
    assert.throws(() => matchBrowserUnits(graph, units, new Set()));
});

test("inactive holds stay in inventory, with missing decisions and activated holds blocked", () => {
  const c = {
    purl: "pkg:cargo/test@1.2.3",
    properties: [{ name: "kubecmdr:intake", value: "held" }],
  };
  checkInventory([c]);
  for (const value of ["missing", "mismatch", "unknown"])
    assert.throws(() =>
      checkInventory([{ ...c, properties: [{ ...c.properties[0], value }] }]),
    );
  const active = {
    name: "kubecmdr:wasm32-unknown-unknown",
    value: "build-only",
  };
  assert.throws(() =>
    checkInventory([{ ...c, properties: [...c.properties, active] }]),
  );
  assert.throws(() => checkInventory([]));
});

test("the hosted CLI rejects a candidate policy before starting a scan", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "gpui-cli-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "Cargo.lock"), "package = []\n");
  writeFileSync(join(dir, "policy.json"), "{}");
  for (const [ref, rejection] of [
    ["branch", /independent CI checkout/],
    ["tag", /fresh hosted output and trusted policy/],
  ]) {
    const r = spawnSync(
      process.execPath,
      [
        resolve("scripts/supply.mjs"),
        "--hosted",
        "test",
        "--policy",
        "policy.json",
      ],
      {
        cwd: dir,
        env: { ...process.env, GITHUB_REF_TYPE: ref },
        encoding: "utf8",
        timeout: 10000,
      },
    );
    assert.equal(r.status, 1, r.stderr);
    assert.match(r.stderr, rejection);
  }
});
