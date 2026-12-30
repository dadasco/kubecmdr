import { id } from "./github.mjs";

const workflowId = 473448794;
const path = ".github/workflows/hosted-amd64.yml";
// The first PR introduces this workflow. Pin the reviewed head file here,
// independently of the PR, before it exists on protected main.
const blob = "2463317136a6d6888087ea88ab24437e031cc559";
const steps = [
  "Require native Linux x64 and matching checkouts",
  "Check approved inputs before building",
  "Build a single-platform image and its compiler records",
  "Compare compiler graphs with the approved native and browser pins",
  "Install locked inventory inputs outside the candidate",
  "Verify the image with the base scanner",
  "Bind the CI results to the AMD64 image and embedded module",
  "Confirm distribution graphs and browser credits against the base",
  "Test the same image over isolated HTTPS",
];

function requireProof(ok) {
  if (!ok) throw Error("Incomplete or mismatched hosted AMD64 evidence");
}
function successful(row) {
  return row.status === "completed" && row.conclusion === "success";
}

// The maintainer preflight independently verifies the six required checks.
// An additional Actions result must be the one job of this exact PR run.
export async function verifyHostedAmd64(api, rev, branch, check) {
  requireProof(
    check.name === "hosted-amd64" &&
      id(check.id) &&
      check.app.id === 15368 &&
      id(check.check_suite.id) &&
      check.head_sha === rev.headSha &&
      successful(check),
  );
  const workflow = "actions/workflows/" + workflowId;
  const file = await api("contents/" + path + "?ref=" + rev.headSha);
  const state = await api(workflow);
  requireProof(
    file.type === "file" &&
      file.path === path &&
      file.sha === blob &&
      state.id === workflowId &&
      state.path === path &&
      state.state === "active",
  );
  const list = await api(
    workflow +
      "/runs?event=pull_request&head_sha=" +
      rev.headSha +
      "&per_page=100",
  );
  requireProof(list.total_count === 1 && list.workflow_runs.length === 1);
  const runId = list.workflow_runs[0].id;
  requireProof(id(runId));
  const endpoint = "actions/runs/" + runId;
  const run = await api(endpoint);
  requireProof(
    run.id === runId &&
      run.workflow_id === workflowId &&
      run.path === path &&
      run.event === "pull_request" &&
      run.run_attempt === 1 &&
      run.repository.id === rev.repoId &&
      run.head_repository.id === rev.sourceRepoId &&
      run.head_sha === rev.headSha &&
      run.head_branch === branch &&
      run.check_suite_id === check.check_suite.id &&
      successful(run) &&
      run.pull_requests.length === 1,
  );
  const pr = run.pull_requests[0];
  requireProof(
    pr.number === rev.prNumber &&
      pr.base.repo.id === rev.repoId &&
      pr.base.ref === "main" &&
      pr.base.sha === rev.baseSha &&
      pr.head.repo.id === rev.sourceRepoId &&
      pr.head.ref === branch &&
      pr.head.sha === rev.headSha,
  );
  const jobs = await api(endpoint + "/jobs?filter=latest&per_page=100");
  requireProof(jobs.total_count === 1 && jobs.jobs.length === 1);
  const job = jobs.jobs[0];
  requireProof(
    job.id === check.id &&
      job.name === check.name &&
      job.run_id === runId &&
      job.run_attempt === 1 &&
      job.head_sha === rev.headSha &&
      successful(job) &&
      steps.every((name) => {
        const matches = job.steps.filter((step) => step.name === name);
        return matches.length === 1 && successful(matches[0]);
      }),
  );
}
