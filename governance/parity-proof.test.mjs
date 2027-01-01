import test from "node:test";
import assert from "node:assert/strict";
import { verifyParity } from "./parity-proof.mjs";
const head = "b".repeat(40),
  base = "a".repeat(40);
function fixture() {
  const repo = { id: 1493706001 };
  const row = { head_sha: head, status: "completed", conclusion: "success" };
  const run = {
    ...row,
    id: 7,
    run_attempt: 1,
    event: "pull_request",
    repository: repo,
    head_repository: repo,
    workflow_id: 458240832,
    path: ".github/workflows/parity.yml",
    check_suite_id: 6,
    pull_requests: [
      {
        number: 8,
        base: { ref: "main", sha: base, repo },
        head: { sha: head, repo },
      },
    ],
  };
  const jobs = ["parity-macos", "parity-windows"].map((name, i) => ({
    ...row,
    name,
    id: i + 1,
    run_id: 7,
    run_attempt: 1,
  }));
  const checks = jobs.map((j) => ({
    ...j,
    app: { id: 15368 },
    check_suite: { id: 6 },
  }));
  const pages = {
    "actions/runs/7": run,
    "actions/runs/7/jobs?filter=latest&per_page=100": { total_count: 2, jobs },
    ["commits/" + head + "/check-runs?filter=all&per_page=100"]: {
      total_count: 2,
      check_runs: checks,
    },
  };
  return {
    run,
    jobs,
    checks,
    verify: () => verifyParity((path) => pages[path], 8, base, head, 7),
  };
}
test("native jobs and checks agree on one PR revision", () =>
  fixture().verify());
for (const [name, alter] of Object.entries({
  detached: (f) => f.run.pull_requests.pop(),
  wrongWorkflow: (f) => f.run.workflow_id++,
  wrongBase: (f) => (f.run.pull_requests[0].base.sha = head),
  wrongPR: (f) => f.run.pull_requests[0].number++,
  fork: (f) => (f.run.head_repository = { id: 12 }),
  stale: (f) => (f.jobs[0].head_sha = base),
  retry: (f) => f.run.run_attempt++,
  wrongJob: (f) => f.jobs[0].id++,
  wrongIssuer: (f) => f.checks[0].app.id++,
  wrongSuite: (f) => f.checks[1].check_suite.id++,
  duplicate: (f) => (f.checks[1].name = f.checks[0].name),
  partial: (f) => f.checks.pop(),
  neutral: (f) => (f.checks[0].conclusion = "neutral"),
  skipped: (f) => (f.jobs[1].conclusion = "skipped"),
  failed: (f) => (f.run.conclusion = "failure"),
}))
  test("reject " + name + " parity evidence", () => {
    const f = fixture();
    alter(f);
    assert.throws(f.verify, /native parity evidence/);
  });

test("native cache transition requires exact base and head workflow blobs", async () => {
  const { liveParity } = await import("./parity-proof.mjs");
  const { parityFixture } = await import("./parity-fixture.mjs");
  const rev = {
    repoId: 1493706001,
    sourceRepoId: 1493706001,
    baseSha: base,
    headSha: head,
    prNumber: 17,
  };
  const old = "b4c62a50423490ac02e37d4731b8f55bc9b38364",
    next = "bdfc4520107585c067caab4fcd810421e609ef8b",
    unknown = "9".repeat(40);
  for (const a of [old, next, unknown])
    for (const b of [old, next, unknown]) {
      const { pages, file } = parityFixture(rev);
      const path = "contents/" + file.path + "?ref=";
      pages[path + base] = { ...file, sha: a };
      pages[path + head] = { ...file, sha: b };
      const result = liveParity(async (key) => pages[key], rev);
      if (a === next && b === next) assert.equal((await result).id, 7);
      else await assert.rejects(result);
    }
});

import { maintainer, pin, rev } from "./swiftvm-fixture.mjs";
import { reviewClient } from "./native.mjs";
import { templates } from "./prepare.mjs";
import { reconcile } from "./app.mjs";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { connectorFixture } from "../scripts/native-fixture.mjs";

const policy = { controller: pin, transitionBranch: "codex/parity-cutover" };
const workflow = ".github/workflows/parity.yml";
const hosted = "bdfc4520107585c067caab4fcd810421e609ef8b";
const comparison = "compare/" + rev.baseSha + "..." + rev.headSha;

async function transition(bridge = false, selected = policy) {
  const f = await maintainer();
  const diff = f.pages[comparison];
  f.checks.find((c) => c.name === "kubecmdr-policy").completed_at =
    new Date().toISOString();
  const tree = "f".repeat(40);
  f.pr.head.ref = policy.transitionBranch;
  if (bridge)
    f.pages["contents/" + workflow + "?ref=" + rev.baseSha] = {
      ...f.definition,
      sha: hosted,
    };
  diff.files = [
    { filename: workflow, status: "modified", sha: f.definition.sha },
  ];
  diff.commits[0].commit.message =
    "Review-OpenAI: native\nReview-Impact: internal\nReview-Docs: Operations guide";
  diff.commits[0].commit.tree = { sha: tree };
  f.pages["git/commits/" + rev.merge].tree = { sha: tree };
  const common = [
    "package.json",
    "package-lock.json",
    "src-tauri/Cargo.toml",
    "Cargo.lock",
    "src-tauri/tauri.conf.json",
    "CHANGELOG.md",
    ".github/workflows/quality.yml",
    ".github/workflows/dependencies.yml",
  ].map((path) => {
    const bytes = readFileSync(path);
    const sha = createHash("sha1")
      .update("blob " + bytes.length + "\0")
      .update(bytes)
      .digest("hex");
    f.pages["git/blobs/" + sha] = {
      encoding: "base64",
      sha,
      content: bytes.toString("base64"),
    };
    return { path, sha, type: "blob", mode: "100644", size: bytes.length };
  });
  for (const sha of [rev.baseSha, rev.headSha]) {
    const definition = f.pages["contents/" + workflow + "?ref=" + sha];
    f.pages["git/trees/" + sha + "?recursive=1"] = {
      truncated: false,
      tree: [
        ...common,
        { path: workflow, sha: definition.sha, type: "blob", mode: "100644" },
      ],
    };
  }
  f.pages["pulls?state=all&sort=created&direction=asc&per_page=100&page=1"] = [
    f.pr,
  ];
  f.pages["pulls/17/reviews?per_page=100&page=1"] = [];
  const connector = connectorFixture();
  const api = Object.assign(
    async (path, ...args) =>
      path.startsWith("issues/") ? connector.api(path) : f.api(path, ...args),
    f.api,
  );
  api.nativeInfo = connector.api.nativeInfo;
  api.threads = async () => ({
    headRefOid: rev.headSha,
    baseRefOid: rev.baseSha,
    reviewThreads: { totalCount: 0, nodes: [] },
  });
  const config = {
    ...templates().config,
    installationId: 62,
    trustedBase: rev.baseSha,
  };
  const client = reviewClient(
    api,
    config,
    { GITHUB_JOB: "verify", NATIVE_REVIEW_ENABLED: "true" },
    selected,
  );
  return { ...f, api, diff, run: () => reconcile(rev.repoId, 17, client) };
}

test("policy publishes private evidence before parity or connector, then revokes stale results", async () => {
  const f = await transition(true);
  f.checks.length = 0;
  delete f.api.nativeInfo;
  await assert.rejects(f.run());
  const rows = f.checks.filter((c) => c.name !== "kubecmdr-policy");
  assert.equal(rows.length, 6);
  assert.ok(rows.every((c) => c.conclusion === "success"));
  assert.equal(
    f.checks.find((c) => c.name === "kubecmdr-policy").conclusion,
    "failure",
  );
  f.receipts.pop();
  await f.run();
  assert.ok(f.checks.every((c) => c.conclusion === "failure"));
});

test("signed bridge and steady state both require original SwiftVM proofs for policy", async () => {
  for (const bridge of [true, false]) {
    const f = await transition(bridge);
    assert.equal(await f.run(), true);
    f.main.object.sha = rev.headSha;
    await f.run();
    assert.ok(
      f.checks
        .filter((c) => c.app.id === 6214250)
        .every((c) => c.conclusion === "failure"),
    );
  }
});

test("the transition rejects other workflows, unrelated edits and unsigned inputs before any private read", async () => {
  for (const change of [
    (f) => (f.pr.head.ref = "codex/other"),
    (f) => f.diff.files.push({ ...f.diff.files[0], filename: "unrelated" }),
    (f) => (f.diff.commits[0].commit.verification.verified = false),
    (f) => (f.diff.commits[0].author = { id: 123, type: "User" }),
    (f) =>
      (f.pages["contents/" + workflow + "?ref=" + rev.baseSha].sha = "e".repeat(
        40,
      )),
    (f) => (f.definition.sha = hosted),
    (f) => (f.pr.draft = true),
    (f) => (f.pr.merge_commit_sha = null),
    (f) =>
      (f.pages["git/trees/" + rev.baseSha + "?recursive=1"].truncated = true),
  ]) {
    const f = await transition(true);
    let reads = 0;
    f.api.swiftVM = async () => reads++;
    change(f);
    await f.run();
    assert.equal(reads, 0, String(change));
    assert.ok(
      f.checks
        .filter((c) => c.app.id === 6214250)
        .every((c) => c.conclusion === "failure"),
      String(change),
    );
  }
});
test("integration and fork checks retain their separate guest route", async () => {
  for (const change of [
    (f) => (f.pr.head.ref = "CLA-Integration/1"),
    (f) => (f.pr.user = { id: 121, type: "User" }),
    (f) => (f.pr.head.repo = { id: 123 }),
  ]) {
    const f = await transition();
    change(f);
    f.checks.length = 0;
    let privateRuns = 0,
      legacyRuns = 0;
    f.api.swiftVM = async () => privateRuns++;
    f.api.laptop = async () => {
      legacyRuns++;
      return { total_count: 0, workflow_runs: [] };
    };
    await f.run();
    assert.equal(privateRuns, 0);
    assert.ok(legacyRuns > 0);
    assert.equal(f.checks.length, 4);
    assert.ok(f.checks.every((c) => c.conclusion === "failure"));
  }
});

test("protected merge requires fresh originals, not just public successes", async () => {
  const { inspectMaintainer } = await import("./cla-maintainer.mjs");
  const f = await transition(true);
  assert.equal((await inspectMaintainer(f.api, rev, policy)).hostedJobId, null);
  await assert.rejects(inspectMaintainer(f.api, rev, { controller: pin }));
  await assert.rejects(
    inspectMaintainer(f.api, rev, { ...policy, controller: "d".repeat(64) }),
  );
  await assert.rejects(inspectMaintainer((path) => f.api(path), rev, policy));
  f.receipts.pop();
  await assert.rejects(inspectMaintainer(f.api, rev, policy));
});

test("the native requester checks the same reviewed route without parity or a connector receipt", async () => {
  const { requestEvidence } = await import("./native-request.mjs");
  const f = await transition(true);
  f.checks.length = 0;
  delete f.api.nativeInfo;
  assert.equal((await requestEvidence(f.api, rev, policy)).length, 3);
  f.receipts.pop();
  await assert.rejects(requestEvidence(f.api, rev, policy));
  await assert.rejects(requestEvidence((path) => f.api(path), rev, policy));
});

test("operator private reads stay on one separately selected private repository", async () => {
  const { operatorReads } = await import("./native-request.mjs");
  const urls = [];
  const selected = {
    id: 1499430579,
    owner: { id: 206176390 },
    private: true,
    full_name: "dadasco/test",
  };
  const send = async (url, options) => {
    urls.push(url);
    assert.equal(options.headers.Authorization, "Bearer private");
    assert.equal(options.method, "GET");
    assert.equal(options.redirect, "error");
    return {
      ok: true,
      json: async () =>
        url.endsWith("/repositories")
          ? { total_count: 1, repositories: [selected] }
          : { value: 1 },
    };
  };
  await assert.rejects(operatorReads("", send));
  assert.equal(urls.length, 0);
  const api = await operatorReads("private", send);
  assert.deepEqual(await api.swiftVM("git/ref/heads/main"), { value: 1 });
  await assert.rejects(api.swiftVM("../public"));
  await assert.rejects(api.swiftVM("commits/main"));
  assert.deepEqual(await api.swiftVM("commits/" + "c".repeat(40)), {
    value: 1,
  });
  assert.deepEqual(urls, [
    "https://api.github.com/installation/repositories",
    "https://api.github.com/repos/dadasco/test/git/ref/heads/main",
    "https://api.github.com/repos/dadasco/test/commits/" + "c".repeat(40),
  ]);
  selected.private = false;
  await assert.rejects(operatorReads("private", send));
});

test("the approved pilot accepts only the operator's fresh proof binding, once", async () => {
  const { pilot } = await import("./cla-pilot.mjs");
  const { inspectMaintainer } = await import("./cla-maintainer.mjs");
  const { ruleMessage, mergeStatement } = await import("./cla-rule-proof.mjs");
  for (const fault of [
    "none",
    "bootstrap",
    "cleanup",
    "replaced",
    "revoked",
    "stale",
    "moved",
    "second-run",
    "wrong-signature",
    "after-grant",
    "new-policy",
    "late-revocation",
    "late-merge",
  ]) {
    const temporary = ["bootstrap", "cleanup"].includes(fault);
    const selected = temporary ? bootstrapPolicy : policy;
    const f = temporary
      ? await bootstrapFixture(fault === "cleanup")
      : await transition(true);
    const issued = Date.now();
    const policyCheck = f.checks.find((c) => c.name === "kubecmdr-policy");
    policyCheck.completed_at = new Date(
      issued - (fault === "stale" ? 920000 : 1000),
    ).toISOString();
    const rule = f.pages["rulesets/29527607"];
    rule.updated_at = new Date(issued - 5000).toISOString();
    f.pages["rules/branches/main?per_page=100"] = rule.rules.map((r) => ({
      type: r.type,
      ruleset_id: rule.id,
      ruleset_source_type: "Repository",
    }));
    const { handoff } = await inspectMaintainer(f.api, rev, selected);
    assert.ok(handoff);
    const statement = () =>
      mergeStatement(
        ruleMessage(rule, rev, issued, issued),
        f.pr.head.ref,
        "staged",
        handoff,
      );
    if (fault === "stale") {
      assert.throws(statement);
      continue;
    }
    const expected = statement();
    const path = ".github/workflows/cla-pilot.yml";
    const env = {
      PR: "17",
      RULE_ISSUED: String(issued),
      HEAD_SHA: rev.headSha,
      GITHUB_SHA: rev.baseSha,
      GITHUB_RUN_ID: "77",
      GITHUB_RUN_ATTEMPT: "1",
      GITHUB_ACTOR_ID: "152498",
      GITHUB_REPOSITORY_ID: "1493706001",
      GITHUB_EVENT_NAME: "workflow_dispatch",
      GITHUB_REF: "refs/heads/main",
      GITHUB_JOB: "merge",
      GITHUB_WORKFLOW_REF: "dadasco/kubecmdr/" + path + "@refs/heads/main",
    };
    const run = (f.pages["actions/runs/77"] = {
      id: 77,
      repository: f.pr.head.repo,
      head_repository: f.pr.head.repo,
      status: "in_progress",
      event: "workflow_dispatch",
      path,
      actor: f.pr.user,
      run_attempt: 1,
      head_branch: "main",
      head_sha: rev.baseSha,
      created_at: new Date(issued).toISOString(),
      display_title: "Merge maintainer PR #17 at " + rev.headSha,
    });
    f.pages["actions/runs/77/approvals"] = [
      {
        state: "approved",
        user: f.pr.user,
        environments: [{ id: 31386322351, name: "cla-merge" }],
      },
    ];
    const attempts = fault === "second-run" ? [run, { ...run, id: 88 }] : [run];
    f.pages[
      "actions/workflows/cla-pilot.yml/runs?event=workflow_dispatch&branch=main&head_sha=" +
        rev.baseSha +
        "&per_page=100"
    ] = { total_count: attempts.length, workflow_runs: attempts };
    const tree = "f".repeat(40);
    f.pages["commits/" + rev.headSha] = { commit: { tree: { sha: tree } } };
    const row = f.checks.find((c) => c.name === "swiftvm/macos");
    if (fault === "replaced")
      row.external_id = row.external_id.slice(0, -64) + "f".repeat(64);
    if (fault === "revoked") row.conclusion = "failure";
    if (fault === "moved") f.pr.merge_commit_sha = "c".repeat(40);
    if (fault === "new-policy")
      policyCheck.completed_at = new Date(issued).toISOString();
    let writes = 0,
      grants = 0;
    const result = pilot(
      env,
      (path) => {
        if (grants && path.startsWith("actions/workflows/cla-pilot.yml/")) {
          if (fault === "late-revocation") policyCheck.conclusion = "failure";
          if (fault === "late-merge") f.pr.merge_commit_sha = "c".repeat(40);
        }
        return f.api(path);
      },
      (m) => m === expected && fault !== "wrong-signature",
      async (submit) => {
        grants++;
        if (fault === "after-grant") policyCheck.conclusion = "failure";
        await submit(async () => {
          writes++;
          const sha = "e".repeat(40);
          Object.assign(f.pr, {
            merged: true,
            merge_commit_sha: sha,
            merged_by: { id: 371003947, type: "Bot" },
          });
          f.pages["commits/main"] = {
            sha,
            parents: [{ sha: rev.baseSha }, { sha: rev.headSha }],
            commit: { verification: { verified: true }, tree: { sha: tree } },
          };
          return { merged: true, sha };
        });
        return "e".repeat(40);
      },
      selected,
    );
    if (fault === "none" || temporary) await result;
    else await assert.rejects(result);
    assert.equal(writes, Number(fault === "none" || temporary), fault);
    assert.equal(
      grants,
      Number(
        fault === "none" ||
          temporary ||
          fault === "after-grant" ||
          fault.startsWith("late-"),
      ),
      fault,
    );
  }
});

test("refreshing SwiftVM policy success must replace the stale completion time", async () => {
  const f = await transition(true);
  const c = f.checks.find((c) => c.name === "kubecmdr-policy");
  c.completed_at = "2000-01-01T00:00:00Z";
  const started = Date.now() - 1000;
  assert.equal(await f.run(), true);
  assert.ok(Date.parse(c.completed_at) >= started);
});

const privateBase = "1".repeat(40),
  privateHead = "2".repeat(40),
  privateTree = "3".repeat(40);
const bootstrapPolicy = {
  bootstrap: createHash("sha256")
    .update(
      JSON.stringify([
        "kubecmdr/swiftvm-bootstrap/v1",
        privateBase,
        privateHead,
        privateTree,
      ]),
    )
    .digest("hex"),
  transitionBranch: policy.transitionBranch,
  cleanupBranch: "codex/parity-cleanup",
};
async function bootstrapFixture(cleanup = false, selected = bootstrapPolicy) {
  const f = await transition(!cleanup, selected);
  const maintainer = { id: 152498, type: "User" };
  const privateCommit = (sha) => ({
    sha,
    author: { ...maintainer },
    committer: { ...maintainer },
    commit: {
      verification: { verified: true, reason: "valid" },
      tree: { sha: privateTree },
    },
  });
  const merge = {
    ...privateCommit("c".repeat(40)),
    parents: [{ sha: privateBase }, { sha: privateHead }],
    committer: { id: 19864447, login: "web-flow", type: "User" },
  };
  const head = privateCommit(privateHead);
  const read = f.api.swiftVM;
  f.api.swiftVM = async (path) => {
    if (path === "commits/" + "c".repeat(40)) return merge;
    if (path === "commits/" + privateHead) return head;
    return read(path);
  };
  if (cleanup) {
    f.pr.head.ref = bootstrapPolicy.cleanupBranch;
    const filename = "governance/swiftvm-policy.mjs";
    const text = readFileSync(filename, "utf8")
      .replaceAll("\r\n", "\n")
      .replace(
        /^export const swiftPolicy = [\s\S]*?;$/m,
        'export const swiftPolicy = Object.freeze({\n  controller:\n    "' +
          pin +
          '",\n});',
      );
    const sha = createHash("sha1")
      .update("blob " + Buffer.byteLength(text) + "\0")
      .update(text)
      .digest("hex");
    f.diff.files = [{ filename, sha, status: "modified" }];
  }
  return { ...f, privateMerge: merge, privateTip: head };
}

test("a reviewed web-flow merge resolves to the same exact pin for cutover and cleanup", async () => {
  const { requestEvidence } = await import("./native-request.mjs");
  const { inspectMaintainer } = await import("./cla-maintainer.mjs");
  for (const cleanup of [false, true]) {
    const f = await bootstrapFixture(cleanup);
    assert.equal(await f.run(), true);
    const proofs = await requestEvidence(f.api, rev, bootstrapPolicy);
    assert.deepEqual(
      proofs.map((p) => p.controller),
      [pin, pin, pin],
    );
    const temporary = await inspectMaintainer(f.api, rev, bootstrapPolicy);
    const permanent = await inspectMaintainer(f.api, rev, policy);
    assert.notEqual(temporary.handoff.digest, permanent.handoff.digest);
  }
});
test("bootstrap refuses mismatched merge, head, tree, issuer, ref, receipts or second branch", async () => {
  for (const change of [
    (f) => f.privateMerge.parents.reverse(),
    (f) => f.privateMerge.parents.push({ sha: rev.baseSha }),
    (f) => (f.privateMerge.commit.tree.sha = privateBase),
    (f) => (f.privateMerge.commit.verification.reason = "unknown"),
    (f) => f.privateMerge.author.id++,
    (f) => (f.privateMerge.committer.login = "other"),
    (f) => f.privateMerge.committer.id++,
    (f) => (f.privateMerge.sha = rev.headSha),
    (f) => (f.privateTip.commit.verification.verified = false),
    (f) => (f.privateTip.commit.tree.sha = privateHead),
    (f) => f.privateTip.author.id++,
    (f) => (f.main.object.sha = privateHead),
    (f) => (f.main.object.type = "tag"),
    (f) => (f.runs[1].head_sha = privateHead),
    (f) => (f.builds[1].head_sha = privateHead),
    (f) => (f.receipts[0].controller = privateHead),
    (f) => (f.pr.head.ref = "codex/anything"),
    (f) => (f.diff.files[0].sha = privateHead),
    (f) => (f.diff.files[0].filename = "unrelated"),
    (f) => f.diff.files.push({ ...f.diff.files[0] }),
  ]) {
    const f = await bootstrapFixture(true);
    change(f);
    await f.run();
    assert.ok(
      f.checks
        .filter((c) => c.app.id === 6214250)
        .every((c) => c.conclusion === "failure"),
      String(change),
    );
  }
  for (const invalid of [
    { ...bootstrapPolicy, controller: pin },
    { ...bootstrapPolicy, bootstrap: pin },
    { ...bootstrapPolicy, cleanupBranch: undefined },
  ]) {
    const f = await bootstrapFixture(false, invalid);
    await f.run();
    assert.ok(
      f.checks
        .filter((c) => c.app.id === 6214250)
        .every((c) => c.conclusion === "failure"),
    );
  }
});

test("bootstrap rechecks the private ref after resolving the merge", async () => {
  const f = await bootstrapFixture();
  const read = f.api.swiftVM;
  let refs = 0;
  f.api.swiftVM = async (path) => {
    if (path === "git/ref/heads/main" && ++refs > 1)
      return { ...f.main, object: { type: "commit", sha: privateHead } };
    return read(path);
  };
  await f.run();
  assert.ok(refs > 1);
  assert.ok(
    f.checks
      .filter((c) => c.app.id === 6214250)
      .every((c) => c.conclusion === "failure"),
  );
});
