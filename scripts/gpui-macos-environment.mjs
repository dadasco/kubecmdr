// Environment metadata only. The eligibility job must never request a deployment.
import { spawnSync } from "node:child_process";

const repo = "dadasco/kubecmdr";
export function checkMacEnvironment(settings, refs) {
  const rules = settings?.protection_rules?.filter(
    (r) => r.type === "required_reviewers",
  );
  const rule = rules?.[0];
  if (
    settings?.name !== "macos-release" ||
    settings.can_admins_bypass !== false ||
    settings.deployment_branch_policy?.custom_branch_policies !== true ||
    settings.deployment_branch_policy.protected_branches !== false ||
    rules?.length !== 1 ||
    rule.prevent_self_review !== true ||
    !Array.isArray(rule.reviewers) ||
    !rule.reviewers.length ||
    !rule.reviewers.every(
      (r) =>
        ["User", "Team"].includes(r.type) &&
        Number.isSafeInteger(r.reviewer?.id) &&
        r.reviewer.id > 0,
    )
  )
    throw Error(
      "Require protected macos-release with independent reviewers and no administrator bypass",
    );
  const policies = refs?.branch_policies;
  if (
    refs?.total_count !== 2 ||
    !Array.isArray(policies) ||
    policies.length !== 2 ||
    !policies.some((p) => p.type === "branch" && p.name === "main") ||
    !policies.some((p) => p.type === "tag" && p.name === "v*")
  )
    throw Error("Restrict macos-release to main and v* tags");
}

function read(path) {
  const result = spawnSync(
    "gh",
    [
      "api",
      "--hostname",
      "github.com",
      "--method",
      "GET",
      "repos/" + repo + "/environments/macos-release" + path,
    ],
    { encoding: "utf8", timeout: 30000 },
  );
  if (result.status !== 0)
    throw Error(
      "macos-release metadata unavailable. Check that the environment exists and is readable.",
    );
  return JSON.parse(result.stdout);
}
if (import.meta.main) {
  if (
    process.env.GITHUB_ACTIONS === "true" &&
    (process.env.GITHUB_REPOSITORY !== repo ||
      process.env.GITHUB_REPOSITORY_ID !== "1493706001" ||
      process.env.GITHUB_REPOSITORY_OWNER_ID !== "206176390")
  )
    throw Error("Unexpected Mac release repository");
  checkMacEnvironment(read(""), read("/deployment-branch-policies"));
  console.log(
    "Mac deployment review and ref restrictions verified. Credentials were not inspected.",
  );
}
