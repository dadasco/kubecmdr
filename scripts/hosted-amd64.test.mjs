import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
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
