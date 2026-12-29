import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  checkBrowserTerms,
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
