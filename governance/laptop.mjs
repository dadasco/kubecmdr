import { resolveController } from "./swiftvm-bootstrap.mjs";
import { isDeepStrictEqual } from "node:util";
import { createHash } from "node:crypto";
import { id, revision } from "./github.mjs";
import { all, requireEvidence as verify } from "./installation.mjs";

export const privateId = 1499430579;
export const names = ["docs-release", "unit-tests", "dependencies"];
export const controller =
  "c1d0c06b91c4268c762084cfac547b3d34f43ab06f4f199ec5bf087d165d517d";
const quality =
  "8b91b230c41459c8dc44ca9ad51feb9986cbfe4517337dbc277d35974820d2fa";
const dependencies =
  "a34ddb40d3492439251632ed9a68eb870b81c144715e9e46fa8c59d8af006b00";
const hash = (data) => createHash("sha256").update(data).digest("hex");

export async function laptopRoute(base, head, read) {
  async function match(files) {
    const q = hash(await read(files.get(".github/workflows/quality.yml")));
    const d = hash(await read(files.get(".github/workflows/dependencies.yml")));
    verify((q === quality) === (d === dependencies));
    return q === quality;
  }
  const enabled = await match(head);
  verify(enabled || !(await match(base)));
  return enabled;
}

export async function laptopEvidence(api, target, external = false) {
  const rev = revision(target);
  verify(
    rev.repoId === 1493706001 && (external || rev.sourceRepoId === rev.repoId),
  );
  const prefix =
    "mac-v1 " +
    (external ? "guest" : "signed") +
    "-" +
    [rev.prNumber, rev.baseSha, rev.headSha].join("-") +
    " ";
  const list = await all(
    api,
    "actions/workflows/checks.yml/runs?branch=main&event=workflow_dispatch",
    "workflow_runs",
  );
  return verifyRun(api, rev, external, prefix, list, controller);
}

export async function verifyRun(api, rev, external, prefix, list, expected) {
  const matches = list.filter((r) => r.display_title?.startsWith(prefix));
  verify(matches.length > 0 && matches.every((r) => id(r.run_number)));
  matches.sort((a, b) => b.run_number - a.run_number);
  const run = matches[0];
  const slot = run.display_title.slice(prefix.length);
  const passed = (item) =>
    item.status === "completed" && item.conclusion === "success";
  verify(
    matches[1]?.run_number !== run.run_number &&
      /^trusted-mac-[0-9a-f]{24}$/.test(slot) &&
      run.repository.id === privateId &&
      run.head_repository.id === privateId &&
      run.actor.id === 152498 &&
      run.triggering_actor.id === 152498 &&
      run.event === "workflow_dispatch" &&
      run.head_branch === "main" &&
      run.path === ".github/workflows/checks.yml" &&
      id(run.id) &&
      run.run_attempt === 1 &&
      passed(run) &&
      hash(run.head_sha) === expected,
  );
  const jobs = await all(
    api,
    "actions/runs/" + run.id + "/attempts/1/jobs",
    "jobs",
  );
  const job = jobs[0];
  const steps = [
    "Set up job",
    "Verify ticket and run Quality and Dependencies",
    "Complete job",
  ];
  verify(
    jobs.length === 1 &&
      id(job.id) &&
      job.run_id === run.id &&
      job.run_attempt === 1 &&
      job.head_sha === run.head_sha &&
      job.name === "checks" &&
      job.runner_group_name === "Default" &&
      id(job.runner_id) &&
      job.labels.length === 1 &&
      job.labels[0] === slot &&
      job.runner_name === slot &&
      passed(job) &&
      job.steps.length === steps.length &&
      steps.every(
        (name, i) => job.steps[i].name === name && passed(job.steps[i]),
      ),
  );
  return names.map((name) => ({
    ...rev,
    name,
    verified: true,
    conclusion: "success",
    runId: run.id,
    jobId: job.id,
    controller: expected,
    external,
  }));
}

// Match the private controller. The namespace can only remove trust.
export function requiresGuest(pr, { repoId, maintainerId }) {
  verify(typeof pr.name === "string" && pr.name.length > 0);
  return (
    pr.authorId !== maintainerId ||
    pr.sourceRepoId !== repoId ||
    pr.name.toLowerCase().startsWith("cla-integration/")
  );
}

// Staged only. The expected digest comes from reviewed App code. Never
// derive it from a run, candidate checkout or workflow input.
export async function verifySwiftVMRun(
  api,
  target,
  os,
  expected,
  readHostReceipt,
) {
  const rev = revision(target);
  const merge = target.merge;
  verify(
    rev.repoId === 1493706001 &&
      rev.sourceRepoId === rev.repoId &&
      typeof merge === "string" &&
      /^[a-f0-9]{40}$/.test(merge) &&
      new Set([rev.baseSha, rev.headSha, merge]).size === 3 &&
      ["macos", "windows", "linux"].includes(os),
  );
  const prefix =
    "swift-v1 " +
    os +
    " signed-" +
    [rev.prNumber, rev.baseSha, rev.headSha].join("-") +
    "-";
  const list = await all(
    api,
    "actions/workflows/swiftvm.yml/runs?branch=main&event=workflow_dispatch",
    "workflow_runs",
  );
  const matches = list.filter((r) => r.display_title?.startsWith(prefix));
  verify(matches.length === 1);
  const [run] = matches;
  const ticketPrefix = prefix + merge + " ";
  verify(run.display_title.startsWith(ticketPrefix));
  const ticket = /^(swift-[0-9a-f]{32}) ([1-9]\d{9})$/.exec(
    run.display_title.slice(ticketPrefix.length),
  );
  const passed = (item) =>
    item.status === "completed" && item.conclusion === "success";
  verify(
    ticket &&
      list.filter((r) => r.display_title?.includes(" " + ticket[1] + " "))
        .length === 1 &&
      id(run.id) &&
      run.run_attempt === 1 &&
      run.repository.id === privateId &&
      run.head_repository.id === privateId &&
      run.actor.id === 152498 &&
      run.triggering_actor.id === 152498 &&
      run.event === "workflow_dispatch" &&
      run.head_branch === "main" &&
      run.path === ".github/workflows/swiftvm.yml" &&
      passed(run) &&
      /^[a-f0-9]{40}$/.test(run.head_sha) &&
      hash(run.head_sha) === expected,
  );
  const jobs = await all(
    api,
    "actions/runs/" + run.id + "/attempts/1/jobs",
    "jobs",
  );
  const [job] = jobs;
  const steps = [
    "Set up job",
    "Verify source",
    "Build application",
    "Run tests",
    "Rehearse package",
    "Complete job",
  ];
  verify(
    jobs.length === 1 &&
      id(job.id) &&
      job.run_id === run.id &&
      job.run_attempt === 1 &&
      job.head_sha === run.head_sha &&
      job.name === "swift-" + os &&
      job.runner_group_name === "Default" &&
      id(job.runner_id) &&
      job.runner_name === ticket[1] &&
      job.labels.length === 1 &&
      job.labels[0] === ticket[1] &&
      passed(job) &&
      job.steps.length === steps.length &&
      steps.every(
        (name, i) => job.steps[i].name === name && passed(job.steps[i]),
      ),
  );
  // Expiry bounds execution. An App sweep can observe a completed job later.
  const created = Date.parse(run.created_at),
    completed = Date.parse(job.completed_at);
  const expires = Number(ticket[2]) * 1000;
  verify(
    created <= completed && completed < expires && expires - created <= 9000000,
  );
  // Only a separately trusted host reader can attest to the final probe
  // and disposal. Actions data and public PR inputs cannot supply it.
  verify(typeof readHostReceipt === "function");
  const receipt = await readHostReceipt(ticket[1]);
  verify(
    isDeepStrictEqual(receipt, {
      version: 1,
      privateId,
      ...rev,
      merge,
      os,
      controller: run.head_sha,
      runId: run.id,
      jobId: job.id,
      runnerId: job.runner_id,
      attempt: 1,
      slot: ticket[1],
      expires: Number(ticket[2]),
    }),
  );
  const main = await api("git/ref/heads/main");
  verify(
    main.ref === "refs/heads/main" &&
      main.object.type === "commit" &&
      main.object.sha === run.head_sha,
  );
  return {
    ...rev,
    merge,
    os,
    runId: run.id,
    jobId: job.id,
    attempt: 1,
    controller: expected,
  };
}

export const platforms = ["macos", "windows", "linux"];

// Bind the original private identities without exposing run numbers, URLs,
// controller revisions or runner labels to public PRs.
export function swiftBinding(proof) {
  return [
    "swift-v1",
    proof.os,
    proof.prNumber,
    proof.baseSha,
    proof.headSha,
    proof.merge,
    hash(JSON.stringify(proof)),
  ].join("/");
}

export async function swiftResults(api, target, expected) {
  const pin = await resolveController(api.swiftVM, expected);
  const rev = revision(target);
  const proofs = await Promise.all(
    platforms.map((os) =>
      verifySwiftVMRun(api.swiftVM, target, os, pin, api.readHostReceipt),
    ),
  );
  for (const key of ["runId", "jobId"])
    verify(new Set(proofs.map((p) => p[key])).size === platforms.length);
  const pr = await api("pulls/" + rev.prNumber);
  verify(
    pr.number === rev.prNumber &&
      pr.state === "open" &&
      pr.merged === false &&
      pr.user.id === 152498 &&
      pr.user.type === "User" &&
      pr.head.repo.id === rev.repoId &&
      pr.base.repo.id === rev.repoId &&
      pr.base.ref === "main" &&
      pr.head.sha === rev.headSha &&
      pr.base.sha === rev.baseSha &&
      pr.merge_commit_sha === target.merge &&
      !requiresGuest(
        {
          authorId: pr.user.id,
          sourceRepoId: pr.head.repo.id,
          name: pr.head.ref,
        },
        { repoId: 1493706001, maintainerId: 152498 },
      ),
  );
  const merge = await api("git/commits/" + target.merge);
  verify(
    merge.sha === target.merge &&
      merge.parents.length === 2 &&
      merge.parents[0].sha === rev.baseSha &&
      merge.parents[1].sha === rev.headSha &&
      (await api("branches/main")).commit.sha === rev.baseSha,
  );
  return proofs;
}
