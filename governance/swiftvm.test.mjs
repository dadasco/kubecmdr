import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { parse } from "yaml";
import * as laptop from "./laptop.mjs";
import * as evidence from "./evidence.mjs";
import * as parity from "./parity-proof.mjs";
import {
  rev,
  sha,
  pin,
  config,
  file,
  sample,
  next,
  maintainer,
} from "./swiftvm-fixture.mjs";
test("SwiftVM proof binds one original run and every mandatory step", async () => {
  assert.equal(typeof laptop.verifySwiftVMRun, "function");
  const check = (f) =>
    laptop.verifySwiftVMRun(
      f.api.swiftVM,
      rev,
      "macos",
      pin,
      f.api.readHostReceipt,
    );
  const proof = await check(sample());
  assert.deepEqual(proof, {
    ...rev,
    os: "macos",
    runId: 21,
    jobId: 31,
    attempt: 1,
    controller: pin,
  });
  for (const change of [
    (f) => f.runs.push({ ...f.runs[0], id: 99 }),
    (f) =>
      f.runs.push({
        ...f.runs[0],
        id: 99,
        display_title: f.runs[0].display_title.replace(rev.merge, sha),
      }),
    (f) => f.runs[0].actor.id++,
    (f) => f.runs[0].triggering_actor.id++,
    (f) => f.runs[0].repository.id++,
    (f) => f.runs[0].head_repository.id++,
    (f) => f.runs[0].run_attempt++,
    (f) => (f.runs[0].event = "push"),
    (f) => (f.runs[0].path = "other"),
    (f) => (f.runs[0].head_sha = rev.headSha),
    (f) =>
      (f.runs[0].display_title = f.runs[0].display_title.replace(
        rev.baseSha,
        sha,
      )),
    (f) =>
      (f.runs[0].display_title = f.runs[0].display_title.replace(
        rev.merge,
        sha,
      )),
    (f) => (f.main.object.sha = rev.headSha),
    (f) => (f.builds[0].completed_at = "2026-01-01T02:30:00Z"),
    (f) => (f.builds[0].steps[3].conclusion = "skipped"),
    (f) => f.builds[0].steps.reverse(),
    (f) => f.builds[0].labels.push("other"),
    (f) => (f.builds[0].runner_name = "other"),
    (f) => (f.builds[0].name = "swift-linux"),
    (f) => f.builds[0].run_attempt++,
    (f) => (f.builds[0].head_sha = rev.headSha),
    (f) => f.builds.push(f.builds[0]),
  ]) {
    const f = sample();
    change(f);
    await assert.rejects(check(f), String(change));
  }
});

test("only a matching trusted host receipt can complete a successful Actions job", async () => {
  const f = sample();
  await assert.rejects(
    laptop.verifySwiftVMRun(f.api.swiftVM, rev, "macos", pin),
  );
  for (const key of Object.keys(f.receipts[0])) {
    const changed = sample();
    changed.receipts[0][key] = null;
    await assert.rejects(
      laptop.verifySwiftVMRun(
        changed.api.swiftVM,
        rev,
        "macos",
        pin,
        changed.api.readHostReceipt,
      ),
      key,
    );
  }
  f.checks.length = 0;
  assert.equal((await f.stage()).length, 3);
  // A copy on a workflow run is never a trusted fallback.
  f.runs[0].receipt = f.receipts.shift();
  assert.deepEqual(await f.stage(), []);
  assert.ok(f.checks.every((c) => c.conclusion === "failure"));
  delete f.api.readHostReceipt;
  assert.deepEqual(await f.stage(), []);
});

test("early App publication fails closed, refreshes delayed builds and revokes lost evidence", async () => {
  assert.equal(typeof evidence.stageSwiftVM, "function");
  const f = sample();
  f.checks.length = 0;
  f.builds[1].steps[3].conclusion = "skipped";
  assert.deepEqual(await f.stage(), []);
  assert.equal(f.checks.length, 3);
  assert.ok(f.checks.every((c) => c.conclusion === "failure"));
  const previous = "2000-01-01T00:00:00Z";
  for (const c of f.checks) c.completed_at = previous;
  f.builds[1].steps[3].conclusion = "success";
  const rows = await f.stage();
  assert.ok(
    f.checks.every((c) => Date.parse(c.completed_at) > Date.parse(previous)),
  );
  assert.deepEqual(
    rows.map((x) => x.name),
    ["docs-release", "unit-tests", "dependencies"],
  );
  assert.deepEqual(f.checks.map((c) => c.name).sort(), [
    "swiftvm/linux",
    "swiftvm/macos",
    "swiftvm/windows",
  ]);
  assert.ok(
    f.checks.every(
      (c) => c.conclusion === "success" && c.head_sha === rev.headSha,
    ),
  );
  assert.doesNotMatch(
    JSON.stringify(f.checks),
    new RegExp(sha + "|runner|jobId|runId|swift-[0-9]{32}"),
  );
  const clean = sample();
  f.runs[1].display_title = f.runs[1].display_title.replace(
    f.builds[1].runner_name,
    f.builds[0].runner_name,
  );
  f.builds[1].runner_name = f.builds[1].labels[0] = f.builds[0].runner_name;
  assert.deepEqual(await f.stage(), []);
  assert.ok(f.checks.every((c) => c.conclusion === "failure"));
  f.api.swiftVM = clean.api.swiftVM;
  assert.equal((await f.stage()).length, 3);
  delete f.api.swiftVM;
  assert.deepEqual(await f.stage(), []);
  assert.ok(f.checks.every((c) => c.conclusion === "failure"));
});

test("staged verifier requires exact workflow, App issuer, original evidence and Windows x64", async () => {
  assert.equal(typeof parity.stagedParity, "function");
  const ready = async () => {
    const f = next();
    await f.stage();
    for (const c of f.checks.slice(3)) c.completed_at = "2026-01-01T03:00:00Z";
    return f;
  };
  const f = await ready();
  assert.equal((await f.recheck()).id, 7);
  await assert.rejects(parity.liveParity(f.api, rev));
  for (const change of [
    (f) => f.checks[3].app.id++,
    (f) => (f.checks[3].external_id = f.checks[4].external_id),
    (f) => f.checks.push({ ...f.checks[4] }),
    (f) => (f.checks[3].completed_at = "2026-01-01T05:00:00Z"),
    (f) => f.checks[2].app.id++,
    (f) => (f.jobs[2].steps[0].conclusion = "skipped"),
    (f) => (f.jobs[2].labels = ["ubuntu-24.04"]),
    (f) => (f.jobs[0].steps[0].conclusion = "skipped"),
    (f) => f.builds[0].id++,
    (f) => (f.builds[0].steps[1].conclusion = "skipped"),
    (f) => delete f.api.swiftVM,
    (f) => delete f.api.readHostReceipt,
    (f) => f.receipts.pop(),
    (f) => (f.main.object.sha = rev.headSha),
    (f) => (f.pages["branches/main"].commit.sha = sha),
    (f) => (f.pr.merge_commit_sha = sha),
    (f) => (f.pr.head.ref = "CLA-Integration/1"),
    (f) => (f.pr.state = "closed"),
    (f) => (f.definition.sha = sha),
  ]) {
    const f = await ready();
    change(f);
    await assert.rejects(f.recheck(), String(change));
  }
});

test("staged verifier rejects a second Windows result arriving during verification", async () => {
  const f = next();
  await f.stage();
  for (const c of f.checks.slice(3)) c.completed_at = "2026-01-01T03:00:00Z";
  await f.recheck();
  let reads = 0;
  const api = async (path) => {
    const response = await f.api(path);
    if (response.check_runs && ++reads === 2) {
      const native = response.check_runs.find(
        (c) => c.name === "windows-native",
      );
      return {
        total_count: response.total_count + 1,
        check_runs: [...response.check_runs, { ...native, id: 99 }],
      };
    }
    return response;
  };
  api.swiftVM = f.api.swiftVM;
  api.readHostReceipt = f.api.readHostReceipt;
  await assert.rejects(parity.stagedParity(api, rev, pin));
});

test("public script waits for App evidence and rejects forged or stale responses", async () => {
  const workflow = parse(readFileSync(file, "utf8"));
  for (const os of ["macos", "windows"]) {
    const job = workflow.jobs["parity-" + os];
    assert.equal(job["timeout-minutes"], 315);
    const [step] = job.steps;
    assert.match(step.run, /requireProof\(i < 295\)/);
    const script = step.run.split("\n").slice(1, -2).join("\n");
    const execute = new (async () => {}).constructor(
      "process",
      "fetch",
      "setTimeout",
      script,
    );
    async function consume(change, delay = false) {
      const f = sample();
      await f.stage();
      const env = {
        GITHUB_SHA: rev.merge,
        GITHUB_REPOSITORY_ID: "1493706001",
        GITHUB_REPOSITORY: "dadasco/kubecmdr",
        GITHUB_JOB: "parity-" + os,
        PR: "17",
        BASE: rev.baseSha,
        HEAD: rev.headSha,
        TOKEN: "read",
      };
      change(f);
      const root = "https://api.github.com/repos/dadasco/kubecmdr/";
      const fetch = async (url, options) => {
        assert.equal(options.headers.Authorization, "Bearer read");
        assert.ok(url.startsWith(root));
        const path = url.slice(root.length);
        if (delay && path.startsWith("commits/")) {
          delay = false;
          return {
            ok: true,
            json: async () => ({ total_count: 0, check_runs: [] }),
          };
        }
        return { ok: true, json: () => f.api(path) };
      };
      return execute({ env }, fetch, (callback) => callback());
    }
    await consume(() => {}, true);
    for (const change of [
      (f) => f.checks[2].app.id++,
      (f) => (f.checks[2].conclusion = "failure"),
      (f) => f.checks.push({ ...f.checks[2] }),
      (f) =>
        (f.checks[2].external_id = f.checks[2].external_id.replace(
          rev.baseSha,
          sha,
        )),
      (f) => (f.pr.merge_commit_sha = sha),
      (f) => (f.pages["branches/main"].commit.sha = sha),
      (f) => (f.pr.head.sha = sha),
    ])
      await assert.rejects(consume(change), String(change));
  }
});

test("rollback rejects new runs under the old pin and blocks a partial workflow change", async () => {
  const { inspectMaintainer, inspectStagedMaintainer } =
    await import("./cla-maintainer.mjs");
  const f = await maintainer();
  await inspectStagedMaintainer(f.api, rev, pin);

  const old = createHash("sha256").update("e".repeat(40)).digest("hex");
  for (const os of ["macos", "windows", "linux"])
    await assert.rejects(
      laptop.verifySwiftVMRun(
        f.api.swiftVM,
        rev,
        os,
        old,
        f.api.readHostReceipt,
      ),
    );
  await assert.rejects(inspectStagedMaintainer(f.api, rev, old));

  // Only one ref has switched. Neither direction can grant a merge.
  for (const ref of [rev.baseSha, rev.headSha]) {
    const key = "contents/.github/workflows/parity.yml?ref=" + ref;
    const live = sample();
    await parity.liveParity(live.api, rev);
    f.pages[key] = live.definition;
    live.pages[key] = f.definition;
    await assert.rejects(inspectStagedMaintainer(f.api, rev, pin));
    await assert.rejects(inspectMaintainer(f.api, rev));
    await assert.rejects(parity.liveParity(live.api, rev));
    f.pages[key] = f.definition;
  }
  await inspectStagedMaintainer(f.api, rev, pin);
  assert.deepEqual(await evidence.stageSwiftVM(f.api, config, rev, old), []);
  const rows = f.checks.filter((c) => c.name.startsWith("swiftvm/"));
  assert.equal(rows.length, 3);
  assert.ok(rows.every((c) => c.conclusion === "failure"));
  await assert.rejects(inspectStagedMaintainer(f.api, rev, pin));
});

test("read-only maintainer rehearsal retains every live gate and rechecks original jobs", async () => {
  const { revision } = await import("./github.mjs");
  const { inspectMaintainer, inspectStagedMaintainer } =
    await import("./cla-maintainer.mjs");
  assert.equal(typeof inspectStagedMaintainer, "function");
  const f = await maintainer();
  const inspect = () => inspectStagedMaintainer(f.api, revision(rev), pin);
  await inspect();
  await assert.rejects(inspectMaintainer(f.api, rev));
  for (const row of f.checks) {
    row.conclusion = "failure";
    await assert.rejects(inspect(), row.name);
    row.conclusion = "success";
  }
  f.builds[2].steps[4].conclusion = "skipped";
  await assert.rejects(inspect());
  f.builds[2].steps[4].conclusion = "success";
  f.main.object.sha = rev.headSha;
  await assert.rejects(inspect());
  f.main.object.sha = sha;
  let originalRead = false;
  const moved = async (path) => {
    if (
      path.startsWith("commits/" + rev.headSha + "/check-runs?") &&
      originalRead
    )
      f.pr.merge_commit_sha = sha;
    return f.api(path);
  };
  moved.readHostReceipt = f.api.readHostReceipt;
  moved.swiftVM = async (path) => {
    originalRead = true;
    return f.api.swiftVM(path);
  };
  await assert.rejects(inspectStagedMaintainer(moved, revision(rev), pin));
});
