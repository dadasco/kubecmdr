import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import * as evidence from "./evidence.mjs";
import * as parity from "./parity-proof.mjs";
import { parityFixture } from "./parity-fixture.mjs";

const rev = {
  repoId: 1493706001,
  sourceRepoId: 1493706001,
  prNumber: 17,
  headSha: "a".repeat(40),
  baseSha: "b".repeat(40),
  merge: "d".repeat(40),
};
const sha = "c".repeat(40);
const pin = createHash("sha256").update(sha).digest("hex");
const config = { appId: 6214250, trustedBase: rev.baseSha };
const file = "governance/fixtures/swiftvm/parity.yml";

function sample() {
  const { pages, checks, file: definition, jobs } = parityFixture(rev);
  const pr = (pages["pulls/17"] = {
    number: 17,
    user: { id: 152498, type: "User" },
    state: "open",
    merged: false,
    base: { repo: { id: 1493706001 }, sha: rev.baseSha, ref: "main" },
    head: { repo: { id: 1493706001 }, sha: rev.headSha, ref: "topic" },
    merge_commit_sha: rev.merge,
  });
  pages["branches/main"] = { commit: { sha: rev.baseSha } };
  pages["git/commits/" + rev.merge] = {
    sha: rev.merge,
    parents: [{ sha: rev.baseSha }, { sha: rev.headSha }],
  };
  const api = async (path, method, data) => {
    if (path.startsWith("commits/" + rev.headSha + "/check-runs?"))
      return { total_count: checks.length, check_runs: checks };
    if (method === "POST" && path === "check-runs") {
      checks.push({ ...data, id: checks.length + 100, app: { id: 6214250 } });
      return checks.at(-1);
    }
    if (method === "PATCH")
      return Object.assign(
        checks.find((x) => path === "check-runs/" + x.id),
        data,
      );
    if (!pages[path]) throw Error("unexpected public read");
    return pages[path];
  };
  const pass = {
    status: "completed",
    conclusion: "success",
    head_sha: sha,
    run_attempt: 1,
  };
  const runs = [],
    builds = [];
  for (const [i, os] of ["macos", "windows", "linux"].entries()) {
    const slot = "swift-" + String(i).repeat(32);
    runs.push({
      ...pass,
      id: 21 + i,
      repository: { id: 1499430579 },
      head_repository: { id: 1499430579 },
      actor: { id: 152498 },
      triggering_actor: { id: 152498 },
      event: "workflow_dispatch",
      head_branch: "main",
      path: ".github/workflows/swiftvm.yml",
      created_at: "2026-01-01T00:00:00Z",
      display_title: [
        "swift-v1",
        os,
        ["signed", 17, rev.baseSha, rev.headSha, rev.merge].join("-"),
        slot,
        1767234600,
      ].join(" "),
    });
    builds.push({
      ...pass,
      id: 31 + i,
      run_id: 21 + i,
      name: "swift-" + os,
      runner_group_name: "Default",
      runner_id: 41 + i,
      runner_name: slot,
      labels: [slot],
      completed_at: "2026-01-01T01:00:00Z",
      steps: [
        "Set up job",
        "Verify source",
        "Build application",
        "Run tests",
        "Rehearse package",
        "Complete job",
      ].map((name) => ({ ...pass, name })),
    });
  }
  const main = { ref: "refs/heads/main", object: { type: "commit", sha } };
  api.swiftVM = async (path) => {
    if (path === "git/ref/heads/main") return main;
    if (path.startsWith("actions/workflows/swiftvm.yml/runs?"))
      return { total_count: runs.length, workflow_runs: runs };
    const jobs = builds.filter((j) =>
      path.startsWith("actions/runs/" + j.run_id + "/attempts/1/jobs?"),
    );
    return { jobs, total_count: jobs.length };
  };
  const receipts = ["macos", "windows", "linux"].map((os, i) => ({
    version: 1,
    privateId: 1499430579,
    ...rev,
    os,
    controller: sha,
    runId: 21 + i,
    jobId: 31 + i,
    runnerId: 41 + i,
    attempt: 1,
    slot: "swift-" + String(i).repeat(32),
    expires: 1767234600,
  }));
  api.readHostReceipt = async (slot) =>
    receipts.find((item) => item.slot === slot);
  return {
    api,
    receipts,
    checks,
    pr,
    pages,
    runs,
    builds,
    main,
    definition,
    jobs,
    stage: () => evidence.stageSwiftVM(api, config, rev, pin),
    recheck: () => parity.stagedParity(api, rev, pin),
  };
}

function next() {
  const f = sample();
  const bytes = Buffer.from(
    readFileSync(file, "utf8").replaceAll("\r\n", "\n"),
  );
  f.definition.sha = createHash("sha1")
    .update("blob " + bytes.length + "\0")
    .update(bytes)
    .digest("hex");
  f.jobs.push({ ...f.jobs[1], name: "windows-native", id: 9 });
  f.checks.push({ ...f.checks[1], name: "windows-native", id: 9 });
  f.pages["actions/runs/7/jobs?filter=latest&per_page=100"].total_count = 3;
  for (const job of f.jobs) {
    job.runner_group_name = "GitHub Actions";
    job.labels = [job.id === 9 ? "windows-2022" : "ubuntu-24.04"];
    if (job.id !== 9)
      job.steps = [
        {
          name: "Verify App evidence",
          status: "completed",
          conclusion: "success",
          completed_at: "2026-01-01T04:00:00Z",
        },
      ];
  }
  return f;
}

async function maintainer() {
  const { desiredRules } = await import("./rules.mjs");
  const { revision } = await import("./github.mjs");
  const f = next();
  const appChecks = [
    "kubecmdr-policy",
    "laptop/docs-release",
    "laptop/unit-tests",
    "laptop/dependencies",
  ];
  for (const name of appChecks)
    f.checks.push({
      name,
      id: 100 + f.checks.length,
      app: { id: 6214250 },
      head_sha: rev.headSha,
      status: "completed",
      conclusion: "success",
      external_id: JSON.stringify(revision(rev)),
    });
  Object.assign(f.pr, { draft: false, mergeable: true, commits: 1 });
  f.pages["commits/main"] = { sha: rev.baseSha };
  f.pages["rulesets/29527607"] = {
    ...desiredRules(6214250, 6214253).main,
    id: 29527607,
    source_type: "Repository",
    source: "dadasco/kubecmdr",
  };
  f.pages["compare/" + rev.baseSha + "..." + rev.headSha] = {
    status: "ahead",
    merge_base_commit: { sha: rev.baseSha },
    total_commits: 1,
    commits: [
      {
        sha: rev.headSha,
        author: f.pr.user,
        committer: f.pr.user,
        commit: { verification: { verified: true }, message: "change" },
      },
    ],
  };
  await f.stage();
  for (const c of f.checks.slice(7)) c.completed_at = "2026-01-01T03:00:00Z";
  return f;
}

export { rev, sha, pin, config, file, sample, next, maintainer };
