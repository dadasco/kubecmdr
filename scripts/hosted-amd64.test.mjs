import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import assert from "node:assert/strict";
import {
  mkdtempSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { parse } from "yaml";

const workflow = parse(
  readFileSync(".github/workflows/hosted-amd64.yml", "utf8"),
);
const { steps } = workflow.jobs["hosted-amd64"];
test("native image verification uses a disposable x64 runner with no publication path", () => {
  const job = workflow.jobs["hosted-amd64"];
  assert.deepEqual(Object.keys(workflow.on), ["pull_request"]);
  assert.deepEqual(workflow.on.pull_request.branches, ["main"]);
  for (const path of [
    "Dockerfile",
    "scripts/**",
    "policy/**",
    "experiments/gpui-pods/**",
    ".github/workflows/hosted-amd64.yml",
  ])
    assert.ok(workflow.on.pull_request.paths.includes(path));
  assert.deepEqual(Object.keys(workflow.jobs), ["hosted-amd64"]);
  assert.equal(job["runs-on"], "ubuntu-24.04");
  assert.equal(
    job.if,
    "github.repository_id == '1493706001' && github.event.pull_request.head.repo.id == github.repository_id && github.event.pull_request.user.id == 152498 && !startsWith(github.head_ref, 'cla-integration/')",
  );
  assert.doesNotMatch(
    JSON.stringify(workflow),
    /continue-on-error|upload-artifact|--prepare|docker push|--push|secrets\.|id-token|environment"|setup-qemu|self-hosted/,
  );
  assert.ok(steps.every((s) => !s.if));
});
test("the base checks the exact PR head, immutable image and compiler traces before HTTPS", () => {
  const checkouts = steps.filter((s) =>
    s.uses?.startsWith("actions/checkout@"),
  );
  assert.deepEqual(
    checkouts.map((s) => [s.with.path, s.with.ref]),
    [
      ["trusted", "${{ github.event.pull_request.base.sha }}"],
      ["candidate", "${{ github.event.pull_request.head.sha }}"],
    ],
  );
  const commands = steps.map((s) => s.run ?? "").join("\n");
  for (const pattern of [
    /uname -m/,
    /linux\/amd64/,
    /docker image inspect/,
    /--target evidence/,
    /--ignore-scripts/,
  ])
    assert.match(commands, pattern);
  const scan = steps.findIndex((s) =>
    s.run?.includes("node ../trusted/scripts/supply.mjs"),
  );
  const graph = steps.findIndex((s) => s.run?.includes("hostedRestrictions("));
  const https = steps.findIndex((s) =>
    s.run?.includes("scripts/check-image.mjs --image-only"),
  );
  assert.ok(scan > 0 && graph > scan && https > graph);
  assert.equal(steps[scan]["working-directory"], "candidate");
  assert.match(
    steps[scan].run,
    /--policy ..\/trusted\/policy\/dependencies.json/,
  );
  assert.match(steps[scan].run, /--hosted "\$IMAGE_ID"/);
  assert.equal(steps[https]["working-directory"], "trusted");
  assert.match(steps[https].run, /--image-only "\$IMAGE_ID"/);
  assert.match(steps[graph].run, /browserRelease\(/);
});

function inlineModule(step) {
  const match = step.run.match(
    /node --input-type=module <<'JS'\n([\s\S]+)\nJS\n?$/,
  );
  assert.ok(match, step.name);
  return match[1];
}

test("all inline modules parse and compiler pins precede the scan", () => {
  for (const step of steps.filter((s) =>
    s.run?.includes("--input-type=module"),
  )) {
    const result = spawnSync(
      process.execPath,
      ["--input-type=module", "--check"],
      {
        input: inlineModule(step),
        encoding: "utf8",
      },
    );
    assert.equal(result.status, 0, result.stderr);
  }
  const compare = steps.findIndex((s) => s.run?.includes("checkHostedGraph("));
  assert.ok(
    compare > steps.findIndex((s) => s.run?.includes("--target evidence")),
  );
  assert.ok(
    compare <
      steps.findIndex((s) => s.run?.includes("scripts/supply.mjs --policy")),
  );
  assert.equal(steps[compare]["working-directory"], "trusted");
  assert.match(
    steps[compare].run,
    /checkHostedGraph\(target, graph, file === "server.json"\)/,
  );
});

test("CI evidence must match the scanned AMD64 image and its embedded browser", (t) => {
  const input = inlineModule(
    steps.find((s) => s.run?.includes("report.ciTargets")),
  );
  const dir = mkdtempSync(join(tmpdir(), "amd64-evidence-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  mkdirSync(join(dir, "supply"));
  const image = "sha256:" + "1".repeat(64);
  const binary = "2".repeat(64),
    module = "3".repeat(64);
  const targets = ["x86_64-unknown-linux-musl", "wasm32-unknown-unknown"];
  function check(change) {
    const report = {
      errors: [],
      ciTargets: targets.slice(),
      verifiedTargets: [],
    };
    const runtime = {
      image,
      architecture: "amd64",
      binary: "sha256:" + binary,
    };
    const server = {
      target: targets[0],
      sha256: binary,
      wasm: { sha256: module },
    };
    const wasm = { target: targets[1], sha256: module };
    change?.({ report, runtime, server, wasm });
    for (const [name, data] of Object.entries({
      report,
      runtime,
      "hosted-compiler": { server, wasm },
    }))
      writeFileSync(join(dir, "supply", name + ".json"), JSON.stringify(data));
    return spawnSync(process.execPath, ["--input-type=module"], {
      env: { ...process.env, RUNNER_TEMP: dir, IMAGE_ID: image },
      input,
      encoding: "utf8",
    });
  }
  const good = check();
  assert.equal(good.status, 0, good.stderr);
  for (const change of [
    ({ report }) => report.errors.push("unverified"),
    ({ report }) => report.verifiedTargets.push(targets[0]),
    ({ report }) => report.ciTargets.pop(),
    ({ runtime }) => (runtime.architecture = "arm64"),
    ({ runtime }) => (runtime.image = "sha256:" + binary),
    ({ server }) => (server.target = "aarch64-unknown-linux-musl"),
    ({ server }) => (server.sha256 = module),
    ({ wasm }) => (wasm.sha256 = binary),
  ]) {
    const bad = check(change);
    assert.equal(bad.status, 1, String(change));
    assert.match(bad.stderr, /AssertionError/);
  }
});
