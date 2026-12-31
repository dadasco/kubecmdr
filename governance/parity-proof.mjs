import {
  hostedBlob,
  swiftBlob,
  swiftRoute,
  parityPath,
} from "./swiftvm-policy.mjs";
import { swiftResults, swiftBinding, platforms } from "./laptop.mjs";
import { execFileSync } from "node:child_process";

const repo = 1493706001;
function requireProof(value) {
  if (!value) throw Error("Incomplete or mismatched native parity evidence");
}
function successful(row, head) {
  requireProof(
    row.status === "completed" &&
      row.conclusion === "success" &&
      row.head_sha === head,
  );
}

// Historical evidence only. Callers must independently pin the base and head.
export function verifyParity(read, number, base, head, id) {
  verifyJobs(read, number, base, head, id, ["parity-macos", "parity-windows"]);
}

function verifyJobs(read, number, base, head, id, names) {
  for (const n of [id, number]) requireProof(Number.isSafeInteger(n) && n > 0);
  for (const sha of [base, head])
    requireProof(typeof sha === "string" && /^[a-f0-9]{40}$/.test(sha));
  requireProof(base !== head);
  const path = "actions/runs/" + id;
  const run = read(path);
  successful(run, head);
  requireProof(
    run.id === id &&
      run.event === "pull_request" &&
      run.repository.id === repo &&
      run.head_repository.id === repo &&
      run.workflow_id === 458240832 &&
      run.path === ".github/workflows/parity.yml" &&
      run.pull_requests.length === 1 &&
      Number.isSafeInteger(run.check_suite_id) &&
      Number.isSafeInteger(run.run_attempt),
  );
  const pr = run.pull_requests[0];
  requireProof(
    pr.number === number &&
      pr.base.ref === "main" &&
      pr.base.repo.id === repo &&
      pr.base.sha === base &&
      pr.head.repo.id === repo &&
      pr.head.sha === head,
  );
  const jobs = read(path + "/jobs?filter=latest&per_page=100");
  const checks = read(
    "commits/" + head + "/check-runs?filter=all&per_page=100",
  );
  requireProof(
    jobs.total_count === names.length &&
      jobs.jobs.length === names.length &&
      checks.total_count === checks.check_runs.length,
  );
  const ids = new Set();
  for (const name of names) {
    const matching = checks.check_runs.filter((c) => c.name === name);
    requireProof(matching.length === 1);
    const check = matching[0];
    successful(check, head);
    requireProof(
      check.app.id === 15368 &&
        check.check_suite.id === run.check_suite_id &&
        Number.isSafeInteger(check.id),
    );
    const job = jobs.jobs.find((j) => j.name === name);
    requireProof(
      job &&
        job.id === check.id &&
        job.run_id === id &&
        job.run_attempt === run.run_attempt,
    );
    successful(job, head);
    ids.add(job.id);
  }
  requireProof(ids.size === names.length);
}
if (import.meta.main) {
  const [number, base, head, id] = process.argv.slice(2);
  verifyParity(
    (path) =>
      JSON.parse(
        execFileSync("gh", ["api", "repos/dadasco/kubecmdr/" + path], {
          encoding: "utf8",
        }),
      ),
    Number(number),
    base,
    head,
    Number(id),
  );
  console.log(
    "Both native jobs passed for the supplied PR revision. Recheck current refs and policy before merge.",
  );
}

// Called only by the protected App. Never choose a workflow or issuer from a PR.
export async function liveParity(api, rev) {
  return readParity(api, rev, false, hostedBlob);
}

// Separate, read-only rehearsal for the protected App and merge preflight.
// The active path cannot select this verifier by changing a PR or a run.
export async function stagedParity(api, rev, pin) {
  return verifySwiftParity(api, rev, pin, swiftBlob);
}

export async function protectedParity(api, rev, policy) {
  if (policy === null) return liveParity(api, rev);
  const { base, merge } = await swiftRoute(api, rev, policy);
  return verifySwiftParity(api, { ...rev, merge }, policy.controller, base);
}

// This variant is only for reconstructing the operator's signed handoff.
// The merge workflow has no private credentials and must verify the exact
// bindings, check IDs and policy publication in the detached signature.
export async function handoffParity(api, rev, policy) {
  const { base, merge } = await swiftRoute(api, rev, policy);
  return verifySwiftParity(
    api,
    { ...rev, merge },
    policy.controller,
    base,
    true,
  );
}

async function verifySwiftParity(api, rev, pin, base, publicOnly = false) {
  requireProof(typeof pin === "string" && /^[a-f0-9]{64}$/.test(pin));
  const result = await readParity(api, rev, true, base);
  const target =
    rev.merge === undefined
      ? { ...rev, merge: (await api("pulls/" + rev.prNumber)).merge_commit_sha }
      : rev;
  const proofs = publicOnly ? null : await swiftResults(api, target, pin);
  const checks = await api(
    "commits/" + rev.headSha + "/check-runs?filter=all&per_page=100",
  );
  requireProof(
    checks.total_count === checks.check_runs.length &&
      new Set(checks.check_runs.map((c) => c.id)).size === checks.total_count,
  );
  const bindings = [];
  const supplemental = [];
  const windows = checks.check_runs.filter((c) => c.name === "windows-native");
  const [native] = windows;
  requireProof(
    windows.length === 1 &&
      native.app.id === 15368 &&
      native.check_suite.id === result.suite &&
      result.jobs.includes(native.id),
  );
  successful(native, rev.headSha);
  supplemental.push(native);
  for (const os of platforms) {
    const rows = checks.check_runs.filter((c) => c.name === "swiftvm/" + os);
    const prefix = [
      "swift-v1",
      os,
      rev.prNumber,
      rev.baseSha,
      rev.headSha,
      target.merge,
      "",
    ].join("/");
    const [row] = rows;
    requireProof(
      rows.length === 1 &&
        row.app.id === 6214250 &&
        Number.isSafeInteger(row.id) &&
        row.id > 0 &&
        typeof row.external_id === "string" &&
        row.external_id.startsWith(prefix) &&
        /^[a-f0-9]{64}$/.test(row.external_id.slice(prefix.length)) &&
        (publicOnly ||
          row.external_id === swiftBinding(proofs.find((p) => p.os === os))) &&
        Date.parse(row.completed_at) <= result.verifiedAt,
    );
    successful(row, rev.headSha);
    bindings.push(row.external_id);
    supplemental.push(row);
  }
  return { ...result, bindings, supplemental };
}

async function readParity(api, rev, staged, base) {
  const names = ["parity-macos", "parity-windows"];
  if (staged) names.push("windows-native");
  const workflow = "actions/workflows/458240832";
  const definition = parityPath;
  requireProof(rev.repoId === repo && rev.sourceRepoId === repo);
  for (const [sha, blob] of [
    [rev.baseSha, base],
    [rev.headSha, staged ? swiftBlob : hostedBlob],
  ]) {
    const file = await api("contents/" + definition + "?ref=" + sha);
    requireProof(
      file.type === "file" && file.path === definition && file.sha === blob,
    );
  }
  const state = await api(workflow);
  requireProof(
    state.id === 458240832 &&
      state.path === definition &&
      state.state === "active",
  );
  const list = await api(
    workflow +
      "/runs?event=pull_request&head_sha=" +
      rev.headSha +
      "&per_page=100",
  );
  requireProof(list.total_count === 1 && list.workflow_runs.length === 1);
  const id = list.workflow_runs[0].id;
  requireProof(Number.isSafeInteger(id) && id > 0);
  const path = "actions/runs/" + id;
  const jobs = path + "/jobs?filter=latest&per_page=100";
  const checks =
    "commits/" + rev.headSha + "/check-runs?filter=all&per_page=100";
  const data = new Map();
  for (const key of [path, jobs, checks]) data.set(key, await api(key));
  const run = data.get(path);
  requireProof(run.run_attempt === 1 && run.check_suite_id > 0);
  verifyJobs(
    (key) => data.get(key),
    rev.prNumber,
    rev.baseSha,
    rev.headSha,
    id,
    names,
  );
  let verifiedAt = Infinity;
  for (const job of data.get(jobs).jobs) {
    const reader = staged && job.name !== "windows-native";
    if (staged)
      requireProof(
        job.runner_group_name === "GitHub Actions" &&
          job.labels.length === 1 &&
          job.labels[0] === (reader ? "ubuntu-24.04" : "windows-2022"),
      );
    const required = reader
      ? "Verify App evidence"
      : "Run native suites with one compiler cache server";
    const steps = job.steps.filter((s) => s.name === required);
    if (reader)
      verifiedAt = Math.min(verifiedAt, Date.parse(steps[0]?.completed_at));
    requireProof(
      job.id > 0 &&
        steps.length === 1 &&
        steps[0].status === "completed" &&
        steps[0].conclusion === "success",
    );
  }
  return {
    id,
    suite: run.check_suite_id,
    ...(staged ? { verifiedAt } : {}),
    jobs: data
      .get(jobs)
      .jobs.map((j) => j.id)
      .sort(),
  };
}
