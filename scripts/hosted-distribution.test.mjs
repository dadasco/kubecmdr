import { spawnSync } from "node:child_process";
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  checkBrowserTerms,
  releaseRevision,
  checkHostedPolicy,
  checkHostedGraph,
  hostedCompilerGraph,
} from "./hosted-distribution.mjs";
const policy = JSON.parse(readFileSync("policy/gpui-intake/hosted.json"));
test("hosted decisions exclude other channels and any changed review inputs", () => {
  checkHostedPolicy(policy);
  for (const patch of [
    { channel: "hosted-ci-only" },
    { graphs: {} },
    { nativeGraphs: {} },
    { approvals: {} },
    { inputs: {} },
  ])
    assert.throws(() => checkHostedPolicy({ ...policy, ...patch }), /decision/);
  assert.equal(Object.keys(policy.approvals).length, 143);
  assert.equal(
    Object.values(policy.approvals).filter((r) => r.role === "runtime").length,
    127,
  );
});
test("an intake decision alone cannot cover a missing, altered or inactive credit", () => {
  const id = "pkg:cargo/gpui@0.3.0",
    row = policy.approvals[id];
  const active = new Map([[id, row.integrity]]);
  const changed = {
    id,
    integrity: row.integrity,
    license: row.license,
    body: "changed",
  };
  assert.throws(
    () => checkBrowserTerms([changed], active, new Map()),
    /credit/,
  );
  assert.throws(() => checkBrowserTerms([], active, active), /Incomplete/);
  assert.throws(
    () => checkBrowserTerms([changed], new Map(), active),
    /notice/,
  );
});
test("a cross graph cannot substitute for either native compiler trace", () => {
  const target = "aarch64-unknown-linux-musl";
  const units = [
    { name: "test", version: "0.1.0", features: ["b", "a"], kind: "lib" },
  ];
  assert.deepEqual(hostedCompilerGraph(units), ["test v0.1.0 features=a,b"]);
  assert.throws(
    () => checkHostedGraph(target, hostedCompilerGraph(units), true),
    /graph/,
  );
  assert.throws(
    () => checkHostedGraph("wasm32-unknown-unknown", [], true),
    /graph/,
  );
  assert.throws(() => checkHostedGraph("aarch64-apple-darwin", []), /graph/);
});

const head = "a".repeat(40);
const tag = {
  GITHUB_ACTIONS: "true",
  GITHUB_EVENT_NAME: "push",
  GITHUB_REPOSITORY: "dadasco/kubecmdr",
  GITHUB_REPOSITORY_ID: "1493706001",
  GITHUB_REPOSITORY_OWNER_ID: "206176390",
  GITHUB_REF_TYPE: "tag",
  GITHUB_REF: "refs/tags/v1.2.3",
  GITHUB_REF_PROTECTED: "true",
  GITHUB_SHA: head,
  GITHUB_WORKFLOW_REF:
    "dadasco/kubecmdr/.github/workflows/versioned.yml@refs/tags/v1.2.3",
  GITHUB_WORKFLOW_SHA: head,
  TRUSTED_SHA: head,
};
test("local preparation requires a clean trusted checkout and cannot run in CI", () => {
  const local = {
    prepare: true,
    same: true,
    trusted: head,
    candidate: head,
    clean: true,
    env: {},
  };
  assert.equal(releaseRevision(local), head);
  for (const patch of [
    { same: false },
    { clean: false },
    { env: tag },
    { env: { GITHUB_ACTIONS: "true" } },
    { env: { GITHUB_REF_TYPE: "tag" } },
    { prepare: false },
    { candidate: "b".repeat(40) },
  ])
    assert.throws(() => releaseRevision({ ...local, ...patch }));
});
test("tag evidence requires the protected versioned workflow and the same exact checkouts", () => {
  const args = {
    prepare: false,
    same: false,
    trusted: head,
    candidate: head,
    clean: true,
    env: tag,
  };
  assert.equal(releaseRevision(args), head);
  assert.equal(
    releaseRevision({
      ...args,
      env: { ...tag, GITHUB_EVENT_NAME: "workflow_dispatch" },
    }),
    head,
  );
  for (const key of Object.keys(tag))
    assert.throws(
      () => releaseRevision({ ...args, env: { ...tag, [key]: "wrong" } }),
      key,
    );
  for (const patch of [
    { same: true },
    { clean: false },
    { trusted: "b".repeat(40) },
    { candidate: "b".repeat(40) },
  ])
    assert.throws(() => releaseRevision({ ...args, ...patch }));
});

test("cached inputs cannot be supplied to PR or tag scans", () => {
  const r = spawnSync(
    process.execPath,
    ["scripts/supply.mjs", "--hosted", "test", "--archives", "anything"],
    { encoding: "utf8" },
  );
  assert.equal(r.status, 1);
  assert.match(r.stderr, /archives require local hosted preparation/);
});
