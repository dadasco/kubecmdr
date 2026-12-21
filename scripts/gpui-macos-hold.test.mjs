import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { mkdtempSync, rmSync, readFileSync } from "node:fs";
import {
  requireDmgCheckout,
  reportDmgEligibility,
  directDmgScope,
  checkDmgHoldEvidence,
} from "./gpui-macos-hold.mjs";
const scope = directDmgScope();
const ids = [...scope.libraries, ...scope.additionalLibraries];
const all = [...ids, ...scope.identifiers];
const pkg = (id) => {
  const [name, version] = id.slice(10).split("@");
  return { name, version };
};
function fixture() {
  return {
    evidence: {
      lock: new Map(all.map((id) => [id, true])),
      active: new Map(ids.map((id) => [id, true])),
      runtime: new Set(ids),
      observed: [...all],
      units: ids.map((id) => ({ id })),
    },
    verified: [...ids],
    embedded: all.map(pkg),
  };
}
const check = ({ evidence, verified, embedded }) =>
  checkDmgHoldEvidence(evidence, verified, embedded);
test("direct DMG reconciles all ten holds and requires the exact reviewed files", () => {
  assert.equal(scope.libraries.length, 8);
  assert.equal(scope.additionalLibraries.length, 3);
  assert.deepEqual(scope.identifiers, [
    "pkg:cargo/block2@0.5.1",
    "pkg:cargo/objc2-quartz-core@0.2.2",
  ]);
  for (const id of scope.identifiers) {
    const f = fixture();
    f.evidence.active.set(id, true);
    assert.throws(() => check(f), /Unapproved Apple/);
  }
  assert.deepEqual(scope.absent, [
    "pkg:cargo/objc2-exception-helper@0.1.1",
    "pkg:cargo/objc2-web-kit@0.3.2",
  ]);
  assert.deepEqual(check(fixture()), scope);
  for (const changed of [
    "policy/apple-hold.json",
    "policy/gpui-intake/macos-dmg.json",
    "experiments/gpui-pods/Cargo.lock",
  ])
    assert.throws(
      () =>
        directDmgScope(
          (file) =>
            readFileSync(file, "utf8") + (file === changed ? "changed" : ""),
        ),
      /Recheck Apple/,
    );
});
test("neither legacy package, replacements nor aliases can enter any source of DMG evidence", () => {
  for (const id of [
    ...scope.absent,
    "pkg:cargo/objc2_web_kit@1.2.3",
    "pkg:cargo/objc2@9.0.0",
  ]) {
    for (const add of [
      (f) => f.evidence.lock.set(id, true),
      (f) => f.evidence.active.set(id, true),
      (f) => f.evidence.runtime.add(id),
      (f) => f.evidence.units.push({ id, kind: "custom-build" }),
      (f) => f.evidence.observed.push(id),
      (f) => f.embedded.push({ ...pkg(id), kind: "build" }),
      (f) => f.verified.push(id),
    ]) {
      const f = fixture();
      add(f);
      assert.throws(() => check(f), /Unapproved Apple/);
    }
  }
});
test("a missing reviewed occurrence fails even with a complete lock", () => {
  for (const drop of [
    (f) => f.evidence.active.clear(),
    (f) => f.evidence.runtime.delete(ids[0]),
    (f) => f.evidence.units.pop(),
    (f) => f.evidence.observed.pop(),
    (f) => f.embedded.pop(),
    (f) => f.verified.pop(),
  ]) {
    const f = fixture();
    drop(f);
    assert.throws(() => check(f), /Missing required/);
  }
});

const sha = "a".repeat(40);
const tag = "refs/tags/v" + JSON.parse(readFileSync("package.json")).version;
const context = {
  GITHUB_ACTIONS: "true",
  GITHUB_REPOSITORY: "dadasco/kubecmdr",
  GITHUB_REPOSITORY_ID: "1493706001",
  GITHUB_REPOSITORY_OWNER_ID: "206176390",
  GITHUB_REF_PROTECTED: "true",
  GITHUB_EVENT_NAME: "push",
  GITHUB_SHA: sha,
  GITHUB_REF: tag,
};
test("direct DMG requires the protected main checkout or a matching protected version tag", () => {
  const refs = [];
  requireDmgCheckout(context, (ref) => {
    refs.push(ref);
    return sha;
  });
  assert.deepEqual(refs, ["HEAD", "refs/remotes/origin/main", tag]);
  requireDmgCheckout(
    {
      ...context,
      GITHUB_EVENT_NAME: "workflow_dispatch",
      GITHUB_REF: "refs/heads/main",
    },
    () => sha,
  );
  for (const key of Object.keys(context))
    assert.throws(
      () => requireDmgCheckout({ ...context, [key]: "wrong" }, () => sha),
      /protected/,
    );
  for (const ref of refs)
    assert.throws(
      () =>
        requireDmgCheckout(context, (r) => (r === ref ? "b".repeat(40) : sha)),
      /protected/,
    );
  for (const patch of [
    { GITHUB_EVENT_NAME: "workflow_dispatch" },
    { GITHUB_EVENT_NAME: "pull_request" },
    { GITHUB_REF: "refs/heads/main" },
    { GITHUB_REF: tag + "-test" },
  ])
    assert.throws(
      () => requireDmgCheckout({ ...context, ...patch }, () => sha),
      /protected/,
    );
});
test("versioned builds skip DMGs when the workflow is disabled or evidence is unavailable", () => {
  const report = (check, state) => {
    let output = "",
      summary = "";
    reportDmgEligibility(
      check,
      state,
      (line) => (output += line),
      (line) => (summary += line),
    );
    return { output, summary };
  };
  const pass = () => requireDmgCheckout(context, () => sha);
  const fail = () => {
    throw Error("sentinel");
  };
  assert.deepEqual(
    report(pass, () => "active"),
    { output: "macos=true\n", summary: "" },
  );
  for (const result of [
    report(pass, () => "disabled_manually"),
    report(pass, fail),
    report(fail, () => "active"),
  ]) {
    assert.equal(result.output, "macos=false\n");
    assert.match(result.summary, /macOS distribution blocked/);
    assert.doesNotMatch(result.summary, /sentinel/);
  }
});
test("a PR can neither run the DMG gate nor set the versioned output to true", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "dmg-gate-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const env = {
    ...process.env,
    ...context,
    GITHUB_EVENT_NAME: "pull_request",
    GITHUB_OUTPUT: join(dir, "output"),
    GITHUB_STEP_SUMMARY: join(dir, "summary"),
  };
  const run = (...args) =>
    spawnSync(process.execPath, ["scripts/gpui-macos-hold.mjs", ...args], {
      env,
      encoding: "utf8",
    });
  const gate = run();
  assert.equal(gate.status, 1);
  assert.match(gate.stderr, /macOS distribution blocked/);
  assert.equal(run("--report").status, 0);
  assert.equal(readFileSync(env.GITHUB_OUTPUT, "utf8"), "macos=false\n");
  assert.match(
    readFileSync(env.GITHUB_STEP_SUMMARY, "utf8"),
    /macOS distribution blocked/,
  );
});
