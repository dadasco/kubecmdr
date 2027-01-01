import { swiftPolicy } from "./swiftvm-policy.mjs";
import { revision } from "./github.mjs";
import {
  inspectMaintainer,
  inspectPilot,
  recheckHandoff,
  inspectMergeDeployment,
} from "./cla-maintainer.mjs";
import {
  authorityState,
  mergeStatement,
  ruleMessage,
  verifySignature,
} from "./cla-rule-proof.mjs";
import { request, requireEvidence as check } from "./installation.mjs";

const root = "https://api.github.com/repos/dadasco/kubecmdr/";
export async function pilot(env, api, verify, grant, policy = swiftPolicy) {
  const rev = revision({
    repoId: 1493706001,
    sourceRepoId: 1493706001,
    prNumber: Number(env.PR),
    headSha: env.HEAD_SHA,
    baseSha: env.GITHUB_SHA,
  });
  check(String(rev.prNumber) === env.PR);
  const path = "pulls/" + rev.prNumber;
  const branch = (await api(path)).head.ref;
  let handoff;
  const trusted = async (key) => {
    const data = await api(key);
    if (key === path) check(data.head.ref === branch);
    if (key !== "rulesets/29527607") return data;
    const rule = { bypass_actors: [], ...data };
    // The first SwiftVM inspection reconstructs the binding before signature verification.
    if (policy !== null && !handoff) return rule;
    check(
      (await verify(
        mergeStatement(
          ruleMessage(rule, rev, Number(env.RULE_ISSUED), Date.now()),
          branch,
          await authorityState(api),
          handoff,
        ),
      )) === true,
    );
    return rule;
  };
  async function inspect() {
    if (policy === null) return inspectMaintainer(trusted, rev, null);
    return inspectPilot(trusted, rev, policy, async (proof) => {
      handoff = proof;
      await trusted("rulesets/29527607");
      const list = await api(
        "actions/workflows/cla-pilot.yml/runs?event=workflow_dispatch&branch=main&head_sha=" +
          rev.baseSha +
          "&per_page=100",
      );
      const title =
        "Merge maintainer PR #" + rev.prNumber + " at " + rev.headSha;
      const runs = list.workflow_runs.filter((r) => r.display_title === title);
      check(
        list.total_count === list.workflow_runs.length &&
          runs.length === 1 &&
          runs[0].id === Number(env.GITHUB_RUN_ID) &&
          Date.parse(runs[0].created_at) >=
            Math.floor(Number(env.RULE_ISSUED) / 1000) * 1000,
      );
      return true;
    });
  }
  await inspectMergeDeployment(api, env, rev);
  const initial = await inspect();
  const tree = (await api("commits/" + rev.headSha)).commit.tree.sha;
  check(typeof tree === "string" && /^[a-f0-9]{40}$/.test(tree));
  const sha = await grant(async (put) => {
    await inspectMergeDeployment(api, env, rev);
    const current = await inspect();
    check(current.hostedJobId === initial.hostedJobId);
    await trusted("rulesets/29527607");
    const pr = await trusted(path);
    check(
      pr.state === "open" &&
        pr.draft === false &&
        pr.mergeable === true &&
        pr.base.ref === "main" &&
        pr.base.sha === rev.baseSha &&
        pr.head.sha === rev.headSha &&
        pr.head.repo.id === rev.repoId,
    );
    check((await api("commits/main")).sha === rev.baseSha);
    if (policy !== null)
      await recheckHandoff(api, rev, policy, pr.merge_commit_sha, handoff);
    const result = await put(path + "/merge", {
      sha: rev.headSha,
      merge_method: "merge",
    });
    check(
      result.merged === true &&
        typeof result.sha === "string" &&
        /^[a-f0-9]{40}$/.test(result.sha),
    );
    return result.sha;
  });
  // The installation token is already revoked. Never retry a write on read lag.
  const pr = await api(path);
  const main = await api("commits/main");
  check(
    pr.merged === true &&
      pr.base.ref === "main" &&
      pr.head.sha === rev.headSha &&
      pr.merge_commit_sha === sha &&
      pr.merged_by.id === 371003947 &&
      pr.merged_by.type === "Bot" &&
      main.sha === sha &&
      main.parents.length === 2 &&
      main.parents[0].sha === rev.baseSha &&
      main.parents[1].sha === rev.headSha &&
      main.commit.verification.verified === true &&
      main.commit.tree.sha === tree,
  );
  await trusted("rulesets/29527607");
}
if (import.meta.main) {
  try {
    const env = process.env;
    const { runPilot } = await import("./cla-merge-access.mjs");
    const keys = await request(
      "https://api.github.com/users/astachowiak/gpg_keys",
      env.GH_TOKEN,
      "GET",
    );
    await pilot(
      env,
      (path) => request(root + path, env.GH_TOKEN, "GET"),
      (message) => verifySignature(message, env.RULE_PROOF, keys),
      (submit) => runPilot(env.CLA_MERGE_APP_KEY, submit),
    );
    console.log(
      "Verified App merge, signed parents and tree, protected rules and token revocation.",
    );
  } catch {
    console.error(
      "Stop. Reconcile PR, main, rules and token revocation before further action.",
    );
    process.exitCode = 1;
  }
}
