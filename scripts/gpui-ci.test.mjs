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
  browserTransition,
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

test("CI and direct image verification require the complete 0.3.4 set", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "gpui-version-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const ci = JSON.parse(readFileSync("policy/gpui-intake/ci.json"));
  const direct = JSON.parse(readFileSync("policy/gpui-intake/hosted.json"));
  assert.deepEqual(ci.inputs, direct.inputs);
  assert.equal(Object.keys(ci.inputs).length, 21);
  const versions = [
    "package.json",
    "package-lock.json",
    "src-tauri/Cargo.toml",
    "Cargo.lock",
  ];
  for (const name of Object.keys(ci.inputs)) {
    const file = join(dir, name);
    mkdirSync(join(file, ".."), { recursive: true });
    // Recreate the LF checkout used by hosted Linux, including on Windows.
    writeFileSync(file, readFileSync(name, "utf8").replaceAll("\r\n", "\n"));
  }
  verifyInputs(dir);
  verifyInputs(dir, direct.inputs);
  for (const name of versions) {
    const file = join(dir, name);
    const text = readFileSync(file, "utf8");
    const old = name.endsWith(".json")
      ? text.replaceAll('"version": "0.3.4"', '"version": "0.3.3"')
      : text.replace(
          'name = "kubecmdr-desktop"\nversion = "0.3.4"',
          'name = "kubecmdr-desktop"\nversion = "0.3.3"',
        );
    assert.notEqual(old, text);
    writeFileSync(file, old);
    assert.throws(() => verifyInputs(dir), /input changed/);
    assert.throws(() => verifyInputs(dir, direct.inputs), /input changed/);
  }
});

test("only independent PR checks accept the complete browser builder transition", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "gpui-builder-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const { inputs } = JSON.parse(readFileSync("policy/gpui-intake/hosted.json"));
  const next = {
    ...inputs,
    Dockerfile:
      "82ea54517d58ae302a099a794e43ed7ce5417b0b169a52762bcca3b9d7a6a556",
    "experiments/gpui-pods/bundle.mjs":
      "e7b9d8bed680c11e925c58da3db310aaccfab16c988aebcb464ae2bc10ae771c",
  };
  const pr = {
    GITHUB_ACTIONS: "true",
    GITHUB_REPOSITORY_ID: "1493706001",
    GITHUB_EVENT_NAME: "pull_request",
    GITHUB_REF_TYPE: "branch",
  };
  const laptop = { CI: "true" };
  const swift = {
    CI: "true",
    GITHUB_ACTIONS: "true",
    GITHUB_REPOSITORY_ID: "1499430579",
    GITHUB_EVENT_NAME: "workflow_dispatch",
    GITHUB_REF_TYPE: "branch",
    GITHUB_REF: "refs/heads/main",
    RUNNER_ENVIRONMENT: "self-hosted",
    RUNNER_OS: "Linux",
    RUNNER_ARCH: "ARM64",
    KCM_OS: "linux",
    KCM_PR: "219",
    PHASE: "package",
  };
  for (const [policy, env] of [
    [inputs, pr],
    [undefined, pr],
    [undefined, laptop],
    [undefined, swift],
  ]) {
    assert.equal(browserTransition(dir, next, policy, env), true);
    assert.equal(browserTransition(process.cwd(), next, policy, env), false);
    for (const [name, current] of Object.entries(inputs)) {
      // Revert either changed file alone or modify any of the other 19.
      const mixed = {
        ...next,
        [name]: next[name] === current ? "changed" : current,
      };
      assert.equal(browserTransition(dir, mixed, policy, env), false, name);
    }
  }
  for (const env of [
    {},
    { ...pr, GITHUB_REF_TYPE: "tag" },
    { ...pr, GITHUB_EVENT_NAME: "push" },
    { ...pr, GITHUB_EVENT_NAME: "workflow_dispatch" },
    { ...pr, GITHUB_REPOSITORY_ID: "1" },
    { ...laptop, GITHUB_REF_TYPE: "tag" },
  ])
    assert.equal(browserTransition(dir, next, undefined, env), false);
  assert.equal(browserTransition(dir, next, inputs, laptop), false);
  assert.equal(browserTransition(dir, next, inputs, swift), false);
  for (const key of Object.keys(swift)) {
    const changed = { ...swift, [key]: "other" };
    assert.equal(browserTransition(dir, next, undefined, changed), false, key);
  }
  assert.equal(
    browserTransition(dir, next, { ...inputs, Dockerfile: "changed" }, pr),
    false,
  );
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
