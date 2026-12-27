import test from "node:test";
import assert from "node:assert/strict";
import { checkMacEnvironment } from "./gpui-macos-environment.mjs";
const settings = {
  name: "macos-release",
  can_admins_bypass: false,
  deployment_branch_policy: {
    custom_branch_policies: true,
    protected_branches: false,
  },
  protection_rules: [
    {
      type: "required_reviewers",
      prevent_self_review: true,
      reviewers: [{ type: "User", reviewer: { id: 123 } }],
    },
  ],
};
const refs = {
  total_count: 2,
  branch_policies: [
    { type: "branch", name: "main" },
    { type: "tag", name: "v*" },
  ],
};
test("Mac deployment requires independent review and both exact ref restrictions", () => {
  checkMacEnvironment(settings, refs);
  for (const change of [
    (s) => delete s.can_admins_bypass,
    (s) => (s.can_admins_bypass = true),
    (s) => (s.name = "other"),
    (s) => (s.protection_rules = []),
    (s) => (s.protection_rules[0].prevent_self_review = false),
    (s) => (s.protection_rules[0].reviewers = []),
    (s) => (s.deployment_branch_policy = null),
    (_, r) => (r.total_count = 3),
    (_, r) => r.branch_policies.pop(),
    (_, r) => (r.branch_policies[1].type = "branch"),
    (_, r) => (r.branch_policies[0].name = "Main"),
  ]) {
    const [s, r] = structuredClone([settings, refs]);
    change(s, r);
    assert.throws(() => checkMacEnvironment(s, r));
  }
});
