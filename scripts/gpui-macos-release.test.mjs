import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  requireMacRelease,
  buildMacCandidate,
  readCandidate,
  candidatePaths,
} from "./gpui-macos-release.mjs";
import { mkdtempSync, writeFileSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createHash } from "node:crypto";
const revision = "a".repeat(40);
const env = {
  GITHUB_SHA: revision,
  GITHUB_ACTIONS: "true",
  RUNNER_OS: "macOS",
  RUNNER_ARCH: "ARM64",
  GITHUB_EVENT_NAME: "push",
  GITHUB_REF: "refs/tags/v1.2.3",
};
test("Mac build binds exact protected refs to the host, version and checkout", () => {
  const check = (patch) =>
    requireMacRelease({ ...env, ...patch }, revision, "1.2.3");
  check({});
  check({
    GITHUB_EVENT_NAME: "workflow_dispatch",
    GITHUB_REF: "refs/heads/main",
  });
  for (const patch of [
    { GITHUB_EVENT_NAME: "pull_request" },
    { GITHUB_EVENT_NAME: "workflow_dispatch" },
    { GITHUB_REF: "refs/heads/main" },
    { GITHUB_REF: "refs/tags/v1.2.4" },
    { RUNNER_OS: "Linux" },
    { RUNNER_ARCH: "X64" },
    { GITHUB_SHA: "b".repeat(40) },
    { GITHUB_ACTIONS: "false" },
  ])
    assert.throws(() => check(patch));
});
test("Mac release stages stop at the current hold without disclosing configuration", () => {
  for (const stage of ["build", "check", "verify"]) {
    const result = spawnSync(
      process.execPath,
      ["scripts/gpui-macos-release.mjs", stage],
      {
        encoding: "utf8",
        env: { ...process.env, KUBECMDR_DESKTOP_OAUTH_JSON: "sentinel" },
      },
    );
    assert.equal(result.status, 1);
    assert.match(result.stderr, /macOS distribution blocked/);
    assert.doesNotMatch(result.stdout + result.stderr, /sentinel/);
  }
});
test("Mac replay rejects invalid credentials, stale candidate hashes, commits and traces", async (t) => {
  const base = mkdtempSync(join(tmpdir(), "mac-stage-"));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  await assert.rejects(
    buildMacCandidate(base, revision, "sentinel"),
    /Invalid Desktop/,
  );
  const { work, trace, proof } = candidatePaths(base);
  mkdirSync(work, { recursive: true });
  const record = JSON.stringify({ revision, traceSHA256: "0".repeat(64) });
  writeFileSync(proof, record);
  writeFileSync(trace, "other");
  const pin = createHash("sha256").update(record).digest("hex");
  assert.throws(
    () => readCandidate(base, revision, "0".repeat(64)),
    /candidate evidence/,
  );
  assert.throws(() => readCandidate(base, "b".repeat(40), pin), /revision/);
  assert.throws(() => readCandidate(base, revision, pin), /trace/);
});
