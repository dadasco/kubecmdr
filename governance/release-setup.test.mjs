import test from "node:test";
import assert from "node:assert/strict";
import { desiredRules, nativeParityRules, sourceRules } from "./rules.mjs";
import {
  inspectPublication,
  inspectSetup,
  federation,
} from "./release-setup.mjs";

const prefix = "repo:dadasco@206176390/kubecmdr@1493706001";
const oidc = {
  use_default: true,
  use_immutable_subject: true,
  sub_claim_prefix: prefix,
};
const env = "environments/windows-signing";
const sub = "actions/oidc/customization/sub";

function fixture() {
  const { repository, ...rules } = desiredRules(10, 20);
  rules.authority = {
    name: "CLA merge authority",
    target: "branch",
    enforcement: "active",
    conditions: { ref_name: { include: ["refs/heads/main"], exclude: [] } },
    bypass_actors: [
      {
        actor_type: "Integration",
        actor_id: 6296080,
        bypass_mode: "pull_request",
      },
    ],
    rules: [{ type: "update" }],
  };
  const sets = Object.values(rules).map((rule, i) => ({
    ...rule,
    id: [29527607, 29527609, 29527611, 30037113][i],
    source_type: "Repository",
    source: "dadasco/kubecmdr",
  }));
  const names = [
    "AZURE_CLIENT_ID",
    "AZURE_TENANT_ID",
    "AZURE_SUBSCRIPTION_ID",
    "SIGNING_ENDPOINT",
    "SIGNING_ACCOUNT",
    "SIGNING_PROFILE",
    "WINDOWS_SIGNER_SUBJECT",
  ];
  const data = {
    "": {
      ...repository,
      id: 1493706001,
      owner: { id: 206176390 },
      default_branch: "main",
    },
    "branches/main": { protected: true },
    [sub]: oidc,
    rulesets: sets.map(({ name, id }) => ({ name, id })),
    ...Object.fromEntries(sets.map((rule) => ["rulesets/" + rule.id, rule])),
    "rules/branches/main?per_page=100": [sets[0], sets[3]].flatMap((set) =>
      set.rules.map(({ type }) => ({
        type,
        ruleset_id: set.id,
        ruleset_source_type: "Repository",
      })),
    ),
    [env + "/secrets"]: [{ name: "WINDOWS_RELEASE_DESKTOP_OAUTH_JSON" }],
    [env]: {
      can_admins_bypass: false,
      protection_rules: [
        {
          type: "required_reviewers",
          prevent_self_review: false,
          reviewers: [{ type: "User", reviewer: { id: 152498 } }],
        },
      ],
      deployment_branch_policy: {
        protected_branches: false,
        custom_branch_policies: true,
      },
    },
    [env + "/deployment-branch-policies"]: [{ type: "tag", name: "v*" }],
    [env + "/variables"]: names.map((name) => ({
      name,
      value:
        name === "SIGNING_ENDPOINT"
          ? "https://eus.codesigning.azure.net"
          : "PRIVATE",
    })),
  };
  return {
    data,
    read(path) {
      if (!Object.hasOwn(data, path)) throw new Error("PRIVATE");
      return data[path];
    },
  };
}
test("Entra credential trusts only the pinned GitHub environment subject", () => {
  assert.deepEqual(federation(oidc), {
    name: "kubecmdr-windows-signing",
    issuer: "https://token.actions.githubusercontent.com",
    subject: prefix + ":environment:windows-signing",
    audiences: ["api://AzureADTokenExchange"],
  });
  for (const change of [
    { use_default: false },
    { use_immutable_subject: false },
    { sub_claim_prefix: undefined },
    { sub_claim_prefix: prefix + "0" },
  ])
    assert.throws(() => federation({ ...oidc, ...change }));
});
test("readback compares full rulesets and the expected App IDs", () => {
  const { data, read } = fixture();
  assert.deepEqual(inspectSetup(read, 10, 20), []);
  assert.match(inspectSetup(read, 20, 10).join(), /integration_id/);
  assert.throws(() => inspectSetup(read, 10, 10));
  delete data["rulesets/29527611"].bypass_actors;
  assert.match(inspectSetup(read, 10, 20).join(), /bypass_actors/);
});
test("require the active repository CLA update rule and its sole PR-only App", () => {
  for (const mutate of [
    (r) => r.id++,
    (r) => (r.source = "another/repository"),
    (r) => (r.source_type = "Organization"),
    (r) => (r.enforcement = "disabled"),
    (r) => r.conditions.ref_name.include.push("refs/heads/other"),
    (r) => (r.rules = []),
    (r) => (r.rules[0].parameters = { update_allows_fetch_and_merge: true }),
    (r) => delete r.bypass_actors,
    (r) => r.bypass_actors[0].actor_id++,
    (r) => (r.bypass_actors[0].bypass_mode = "always"),
    (r) => r.bypass_actors.push({ actor_type: "OrganizationAdmin" }),
    (_, d) => d.rulesets.pop(),
    (_, d) => d.rulesets.push(d.rulesets[3]),
    (_, d) => d.rulesets.push({ name: "unknown", id: 9 }),
    (_, d) => d.rulesets[3].id++,
    (_, d) => delete d["rulesets/30037113"],
    (_, d) => (d["rulesets/29527607"].source_type = "Organization"),
    (_, d, e) => e.pop(),
    (_, d, e) => e.push(e[0]),
    (_, d, e) => e.at(-1).ruleset_id++,
    (_, d, e) => (e[0].ruleset_source_type = "Organization"),
    (_, d, e) => (e[0].type = e[1].type),
  ]) {
    const { data, read } = fixture();
    mutate(
      data["rulesets/30037113"],
      data,
      data["rules/branches/main?per_page=100"],
    );
    const issues = inspectSetup(read, 10, 20);
    assert.ok(issues.length, String(mutate));
    assert.doesNotMatch(issues.join(), /PRIVATE/);
  }
  const { data, read } = fixture();
  data.rulesets.reverse();
  data["rules/branches/main?per_page=100"].reverse();
  assert.deepEqual(inspectSetup(read, 10, 20), []);
});

test("Windows signing requires just the maintainer, manual approval even for own runs and only the Google Desktop client", () => {
  for (const mutate of [
    (e) => (e.can_admins_bypass = true),
    (e) => delete e.can_admins_bypass,
    (e) => (e.protection_rules = []),
    (e, r) => e.protection_rules.push(r),
    (e, r) => (r.prevent_self_review = true),
    (e, r) => delete r.prevent_self_review,
    (e, r) => r.reviewers.push(r.reviewers[0]),
    (e, r) => (r.reviewers[0].type = "Team"),
    (e, r) => r.reviewers[0].reviewer.id++,
    (e, r, data) => data[env + "/secrets"].push({ name: "PRIVATE" }),
    (e, r, data) => (data[env + "/secrets"] = []),
    (e, r, data) => (data[env + "/secrets"] = [{ name: "PRIVATE" }]),
    (e, r, data) => delete data[env + "/secrets"],
  ]) {
    const { data, read } = fixture();
    mutate(data[env], data[env].protection_rules[0], data);
    const issues = inspectSetup(read, 10, 20).join();
    assert.match(issues, /windows-signing/i);
    assert.doesNotMatch(issues, /PRIVATE/);
  }
});

test("reports independent blockers without app IDs or sensitive responses", () => {
  const { data, read } = fixture();
  data[""].delete_branch_on_merge = false;
  data["branches/main"].protected = false;
  delete data.rulesets;
  delete data[env];
  const issues = inspectSetup(read).join();
  for (const key of [
    "App IDs",
    "delete_branch_on_merge",
    "main",
    "rulesets",
    "windows-signing",
  ])
    assert.ok(issues.includes(key), issues);
  assert.doesNotMatch(issues, /PRIVATE/);
});
test("rejects extra refs, blank variables, invalid endpoints and unknown subjects", () => {
  const { data, read } = fixture();
  data[env + "/deployment-branch-policies"].push({
    type: "branch",
    name: "v*",
  });
  data[env + "/variables"][0].value = "   ";
  data[env + "/variables"][3].value = "https://PRIVATE";
  data[sub] = {};
  const issues = inspectSetup(read, 10, 20).join();
  for (const key of ["tag", "AZURE_CLIENT_ID", "SIGNING_ENDPOINT", "OIDC"])
    assert.ok(issues.includes(key), issues);
  assert.doesNotMatch(issues, /PRIVATE/);
});

test("source publication checks protection and packaging without reading signing settings", () => {
  const { data, read } = fixture();
  const paths = [];
  data["actions/workflows"] = ["macos-dmg", "windows-exe", "versioned"].map(
    (name) => ({
      path: ".github/workflows/" + name + ".yml",
      state: "disabled_manually",
    }),
  );
  const policyEnv = "environments/openai-policy";
  data[policyEnv] = {
    can_admins_bypass: false,
    deployment_branch_policy: {
      custom_branch_policies: true,
      protected_branches: false,
    },
  };
  data[policyEnv + "/deployment-branch-policies"] = [
    { type: "branch", name: "main" },
  ];
  data[policyEnv + "/secrets"] = [{ name: "POLICY_PRIVATE_KEY" }];
  data[policyEnv + "/variables"] = [
    { name: "POLICY_INSTALLATION_ID", value: "111" },
  ];
  data["actions/organization-variables"] = [];
  data["actions/variables"] = [
    { name: "OPENAI_REVIEW_ENABLED", value: "true" },
    { name: "NATIVE_REVIEW_ENABLED", value: "true" },
  ];
  data["actions/secrets"] = [];
  data["actions/organization-secrets"] = [];
  const packaging = [...data["actions/workflows"]];
  for (const name of [
    "openai-policy",
    "openai-signal",
    "quality",
    "dependencies",
  ])
    data["actions/workflows"].unshift({
      path: ".github/workflows/" + name + ".yml",
      state: "active",
    });
  delete data[sub];
  delete data[env];
  const source = (...ids) =>
    inspectPublication(
      (path) => {
        paths.push(path);
        return read(path);
      },
      ...ids,
    );
  assert.match(source(10, 20).join(), /Release tag creation.*bypass_actors/);
  data["rulesets/29527609"].bypass_actors = [];
  assert.deepEqual(source(10, 20), []);
  assert.deepEqual(source(10, 20, { nativeParity: true }), []);
  const proposed = nativeParityRules(10, 20, { sourceOnly: true });
  assert.deepEqual(proposed, sourceRules(10, 20));
  const baseline = data["rulesets/29527607"];
  data["rulesets/29527607"] = { ...baseline, ...proposed.main };
  proposed.main.rules
    .find((r) => r.type === "required_status_checks")
    .parameters.required_status_checks.pop();
  assert.match(source(10, 20).join(), /required_status_checks/);
  data["rulesets/29527607"] = baseline;
  const rehearsal = () =>
    inspectPublication(read, 10, 20, {
      laptopOnly: true,
      checkWindowsSigning: true,
    });
  const laptop = () => source(10, 20, { laptopOnly: true });
  const workflows = data["actions/workflows"];
  const quality = workflows.find(
    (w) => w.path === ".github/workflows/quality.yml",
  );
  quality.id = 451626181;
  assert.match(laptop().join(), /quality.yml/);
  quality.state = "disabled_manually";
  assert.match(source(10, 20).join(), /Require active workflow .*quality.yml/);
  assert.deepEqual(laptop(), []);
  assert.match(rehearsal().join(), /OIDC.*windows-signing/);
  const signing = fixture().data;
  data[env] = signing[env];
  data[sub] = oidc;
  assert.deepEqual(rehearsal(), []);
  data["rulesets/29527609"].bypass_actors =
    signing["rulesets/29527609"].bypass_actors;
  assert.match(rehearsal().join(), /Release tag creation.*bypass_actors/);
  data["rulesets/29527609"].bypass_actors = [];
  delete data[sub];
  delete data[env];
  assert.match(
    source(undefined, undefined, { laptopOnly: true }).join(),
    /App IDs/,
  );
  for (const change of [
    { state: "disabled_inactivity" },
    { id: 42 },
    { path: "unexpected" },
  ]) {
    const original = { ...quality };
    Object.assign(quality, change);
    assert.match(laptop().join(), /quality.yml/);
    Object.assign(quality, original);
  }
  workflows.push({ ...quality });
  assert.match(laptop().join(), /quality.yml/);
  workflows.pop();
  for (const workflow of workflows.filter((w) => w !== quality)) {
    const state = workflow.state;
    workflow.state = state === "active" ? "disabled_manually" : "active";
    assert.ok(laptop().join().includes(workflow.path));
    workflow.state = state;
  }
  data["rulesets/29527607"].bypass_actors.push({
    actor_type: "OrganizationAdmin",
  });
  assert.match(laptop().join(), /bypass_actors/);
  data["rulesets/29527607"].bypass_actors.pop();
  quality.state = "active";

  for (const scope of ["actions/variables", "actions/organization-variables"]) {
    data[scope].push({ name: "OPENAI_POLICY_ENABLED", value: "true" });
    assert.match(source(10, 20).join(), /legacy/);
    data[scope].pop();
  }
  for (const unsafe of [true, undefined]) {
    data[policyEnv].can_admins_bypass = unsafe;
    assert.match(source(10, 20).join(), /administrator bypass/);
  }
  data[policyEnv].can_admins_bypass = false;
  const key = data[policyEnv + "/secrets"].pop();
  assert.match(source(10, 20).join(), /review App key/);
  data[policyEnv + "/secrets"].push(key, { name: "OPENAI_API_KEY" });
  assert.match(source(10, 20).join(), /review App key/);
  data[policyEnv + "/secrets"].pop();
  data["actions/organization-secrets"].push(key);
  assert.match(source(10, 20).join(), /broad policy/);
  data["actions/organization-secrets"].pop();
  assert.ok(
    !paths.some(
      (path) => path.startsWith("environments/windows-signing") || path === sub,
    ),
  );
  assert.match(source().join(), /App IDs/);
  assert.match(source(20, 10).join(), /integration_id/);
  assert.throws(() => source(10, 10));
  data[policyEnv + "/deployment-branch-policies"].push({
    type: "tag",
    name: "main",
  });
  data["actions/secrets"].push({ name: "POLICY_PRIVATE_KEY" });
  data["actions/variables"][0].value = "false";
  data["actions/workflows"][0].state = "disabled_manually";
  const drift = source(10, 20).join();
  for (const marker of [
    "inactive",
    "main branch",
    "broad policy",
    "active workflow",
  ])
    assert.ok(drift.includes(marker), drift);
  data[policyEnv + "/deployment-branch-policies"].pop();
  data["actions/secrets"].pop();
  data["actions/variables"][0].value = "true";
  data["actions/workflows"][0].state = "active";
  for (const w of packaging) {
    w.state = "active";
    assert.match(source(10, 20).join(), /disabled/);
    w.state = "disabled_manually";
  }
  data["actions/workflows"].pop();
  assert.match(source(10, 20).join(), /versioned/);
  delete data["actions/workflows"];
  assert.match(source(10, 20).join(), /unavailable/);
  assert.match(inspectSetup(read, 10, 20).join(), /OIDC.*windows-signing/);
});

test("source publication rejects missing policy checks and bypasses", () => {
  const { data, read } = fixture();
  data["actions/workflows"] = [];
  data["rulesets/29527607"].bypass_actors.push({
    actor_type: "OrganizationAdmin",
  });
  data["rulesets/29527607"].rules = data["rulesets/29527607"].rules.filter(
    (r) => r.type !== "required_status_checks",
  );
  const issues = inspectPublication(read, 10, 20).join();
  assert.match(issues, /bypass_actors/);
  assert.match(issues, /Protected main settings\.rules/);
});

test("source publication checks the repository independently of signing claims", () => {
  for (const change of [
    { id: 1 },
    { owner: { id: 2 } },
    { default_branch: "other" },
  ]) {
    const { read, data } = fixture();
    Object.assign(data[""], change);
    assert.match(
      inspectPublication(read, 10, 20).join(),
      /repository identity/,
    );
  }
});

test("both default and explicit checks require native jobs from Actions", () => {
  const { data, read } = fixture();
  const preview = () => inspectSetup(read, 10, 20, { nativeParity: true });
  const proposal = nativeParityRules(10, 20);
  assert.deepEqual(proposal, desiredRules(10, 20));
  Object.assign(data["rulesets/29527607"], proposal.main);
  assert.deepEqual(preview(), []);
  assert.deepEqual(inspectSetup(read, 10, 20), []);
  const checks = proposal.main.rules.find(
    (r) => r.type === "required_status_checks",
  ).parameters.required_status_checks;
  assert.equal(checks.length, 6);
  checks.at(-1).integration_id = 10;
  assert.match(inspectSetup(read, 10, 20).join(), /integration_id/);
  assert.match(preview().join(), /integration_id/);
  checks.pop();
  assert.match(preview().join(), /required_status_checks/);
});
