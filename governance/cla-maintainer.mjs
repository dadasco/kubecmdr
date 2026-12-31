import { isDeepStrictEqual } from "node:util";
import { id, revision } from "./github.mjs";
import { requiresGuest } from "./laptop.mjs";
import { verifyHostedAmd64 } from "./hosted-amd64-proof.mjs";
import { liveParity, stagedParity } from "./parity-proof.mjs";
import { desiredRules, drift } from "./rules.mjs";

const repoId = 1493706001,
  maintainerId = 152498,
  policy = 6214250;
function check(value) {
  if (!value) throw Error("Maintainer merge unavailable");
}

// Read-only candidate check. Never expose a portable permit or accept a
// maintainer-authored wrapper around an external change.
export async function inspectMaintainer(api, target) {
  return inspect(api, target, false);
}

// Read-only rehearsal. The pilot cannot select this route. Never grant the
// merge credential access to private reads.
export async function inspectStagedMaintainer(api, target, pin) {
  await inspect(api, target, true, pin);
}

async function inspect(api, target, staged, pin) {
  const rev = revision(target);
  check(
    rev.repoId === repoId &&
      rev.sourceRepoId === repoId &&
      rev.headSha !== rev.baseSha,
  );
  const read = async () => {
    const pr = await api("pulls/" + rev.prNumber);
    check(
      pr.number === rev.prNumber &&
        pr.state === "open" &&
        pr.draft === false &&
        pr.merged === false &&
        pr.mergeable === true &&
        pr.base.repo.id === repoId &&
        pr.base.ref === "main" &&
        pr.base.sha === rev.baseSha &&
        pr.head.sha === rev.headSha &&
        pr.user.type === "User" &&
        !requiresGuest(
          {
            authorId: pr.user.id,
            sourceRepoId: pr.head.repo.id,
            name: pr.head.ref,
          },
          { repoId, maintainerId },
        ) &&
        id(pr.commits) &&
        pr.commits <= 100,
    );
    return [pr.head.ref, pr.commits, staged ? pr.merge_commit_sha : null];
  };
  const initial = await read();
  const diff = await api("compare/" + rev.baseSha + "..." + rev.headSha);
  check(
    diff.status === "ahead" &&
      diff.merge_base_commit.sha === rev.baseSha &&
      diff.total_commits === initial[1] &&
      diff.commits.length === initial[1] &&
      new Set(diff.commits.map((c) => c.sha)).size === initial[1] &&
      diff.commits.at(-1).sha === rev.headSha,
  );
  for (const c of diff.commits) {
    check(
      [c.author, c.committer].every(
        (a) => a?.id === maintainerId && a.type === "User",
      ) &&
        c.commit.verification.verified === true &&
        typeof c.commit.message === "string" &&
        !/co-authored-by\s*:/i.test(c.commit.message),
    );
  }
  const { main } = desiredRules(policy, 6214253);
  const rule = await api("rulesets/29527607");
  check(
    rule.id === 29527607 &&
      rule.source_type === "Repository" &&
      rule.source === "dadasco/kubecmdr" &&
      drift({ main }, { main: rule }).length === 0,
  );
  const jobs = staged
    ? await stagedParity(api, { ...rev, merge: initial[2] }, pin)
    : await liveParity(api, rev);
  const checks = await api(
    "commits/" + rev.headSha + "/check-runs?filter=all&per_page=100",
  );
  check(
    checks.total_count === checks.check_runs.length &&
      new Set(checks.check_runs.map((c) => c.id)).size === checks.total_count &&
      new Set(checks.check_runs.map((c) => c.name)).size === checks.total_count,
  );
  const rows = checks.check_runs.slice();
  for (const extra of jobs.supplemental ?? []) {
    const index = rows.findIndex((c) => c.name === extra.name);
    check(index >= 0 && isDeepStrictEqual(rows[index], extra));
    rows.splice(index, 1);
  }
  const required = main.rules.find((r) => r.type === "required_status_checks")
    .parameters.required_status_checks;
  check(required.length === 6 && (rows.length === 6 || rows.length === 7));
  for (const { context, integration_id } of required) {
    const row = rows.find((c) => c.name === context);
    check(
      id(row?.id) &&
        row.app.id === integration_id &&
        row.head_sha === rev.headSha &&
        row.status === "completed" &&
        row.conclusion === "success",
    );
    if (integration_id === policy)
      check(isDeepStrictEqual(JSON.parse(row.external_id), rev));
    else check(jobs.jobs.includes(row.id));
  }
  const hosted = rows.find((c) => c.name === "hosted-amd64");
  check(rows.length === 6 || hosted);
  if (hosted) await verifyHostedAmd64(api, rev, initial[0], hosted);
  check(
    isDeepStrictEqual(await read(), initial) &&
      (await api("commits/main")).sha === rev.baseSha,
  );
  return { hostedJobId: hosted?.id ?? null };
}

// A completed probe, rerun or approval for another environment cannot grant
// a merge. Require the exact trusted workflow and its first deployment.
export async function inspectDeployment(api, env, target) {
  return deployment(api, env, target, false);
}
export function inspectMergeDeployment(api, env, target) {
  return deployment(api, env, target, true);
}
async function deployment(api, env, target, live) {
  const run = env.GITHUB_RUN_ID;
  const path = live
    ? ".github/workflows/cla-pilot.yml"
    : ".github/workflows/cla-maintainer.yml";
  check(
    typeof run === "string" &&
      /^[1-9]\d*$/.test(run) &&
      id(Number(run)) &&
      env.GITHUB_REPOSITORY_ID === String(repoId) &&
      env.GITHUB_ACTOR_ID === String(maintainerId) &&
      env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
      env.GITHUB_RUN_ATTEMPT === "1" &&
      env.GITHUB_REF === "refs/heads/main" &&
      env.GITHUB_SHA === target.baseSha &&
      env.GITHUB_JOB === (live ? "merge" : "verify") &&
      env.GITHUB_WORKFLOW_REF ===
        "dadasco/kubecmdr/" + path + "@refs/heads/main",
  );
  const url = "actions/runs/" + run;
  const r = await api(url);
  check(
    r.id === Number(run) &&
      r.repository.id === repoId &&
      r.head_repository.id === repoId &&
      r.status === "in_progress" &&
      r.event === "workflow_dispatch" &&
      r.path === path &&
      r.actor.id === maintainerId &&
      r.run_attempt === 1 &&
      r.head_branch === "main" &&
      r.head_sha === target.baseSha &&
      r.display_title ===
        (live ? "Merge maintainer PR #" : "Read-only maintainer PR #") +
          target.prNumber +
          " at " +
          target.headSha,
  );
  const reviews = await api(url + "/approvals");
  check(
    Array.isArray(reviews) &&
      reviews.length === 1 &&
      reviews[0].state === "approved" &&
      reviews[0].user.id === maintainerId &&
      reviews[0].environments.length === 1 &&
      reviews[0].environments[0].id === 31386322351 &&
      reviews[0].environments[0].name === "cla-merge",
  );
}
