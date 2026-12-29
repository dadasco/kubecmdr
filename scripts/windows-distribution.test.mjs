import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { windowsInventoryPins, macInventoryPins } from "./restrictions.mjs";
const read = (p) => readFileSync(new URL("../" + p, import.meta.url));
const policy = JSON.parse(read("policy/gpui-intake/windows.json"));
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
test("Windows graph review changes only the GPUI Windows pin against the five-target inventory", () => {
  const pins = windowsInventoryPins();
  assert.deepEqual(pins, {
    ...macInventoryPins(),
    "x86_64-pc-windows-msvc":
      "ad39076e55177591511e81c8a46671d3c334a30f38ca8eb0ce037769e6ef4201",
  });
  assert.notEqual(pins[policy.target], macInventoryPins()[policy.target]);
  assert.equal(
    policy.fullGraphSHA256,
    "9de3feef57e056c68bd368f15c60e31187949617c7a813dadaabf1b6f74e761e",
  );
  assert.equal(
    policy.lockSHA256,
    sha(
      read("experiments/gpui-pods/Cargo.lock")
        .toString()
        .replaceAll("\r\n", "\n"),
    ),
  );
});
test("Windows records preserve the exact selections and the two library exclusions", () => {
  const intake = JSON.parse(
    read("policy/gpui-intake/dependencies.json"),
  ).approvals;
  const rows = Object.entries(policy.approvals);
  assert.equal(rows.length, 113);
  assert.equal(rows.filter(([, a]) => a.role === "runtime").length, 100);
  assert.deepEqual(
    rows.filter(([, a]) => a.scope).map(([id]) => id),
    ["pkg:cargo/gpui@0.3.0", "pkg:cargo/read-fonts@0.41.0"],
  );
  for (const [id, { role, noticeBlockSHA256, ...record }] of rows) {
    assert.deepEqual(record, intake[id]);
    assert.ok(policy.allowed.includes(record.license));
    assert.ok(["runtime", "build"].includes(role));
    assert.match(noticeBlockSHA256, /^[a-f0-9]{64}$/);
    assert.ok(!policy.identifiers[id]);
  }
  const shared = JSON.parse(read("policy/dependencies.json")).approvals;
  for (const name of [
    "winreg@0.56.0",
    "vswhom@0.1.0",
    "vswhom-sys@0.1.3",
    "windows-sys@0.61.2",
  ]) {
    const id = "pkg:cargo/" + name;
    assert.equal(shared[id].selected, "MIT");
    assert.ok(!policy.identifiers[id] && !policy.approvals[id]);
  }
  const ids = Object.values(policy.identifiers);
  assert.equal(ids.length, 89);
  assert.equal(ids.filter((i) => i.label === "normal").length, 70);
  for (const id of ids)
    assert.deepEqual(Object.keys(id), ["label", "integrity"]);
});

test("Windows notice review fails on missing, reclassified or altered terms", async () => {
  const { checkWindowsTerms } = await import("./windows-distribution.mjs");
  const id = "pkg:cargo/gpui@0.3.0";
  const { license, integrity } = policy.approvals[id];
  const active = new Map([[id, integrity]]);
  const row = { id, integrity, license, body: "changed credit" };
  assert.throws(() => checkWindowsTerms([], active, new Set()), /Incomplete/);
  assert.throws(
    () => checkWindowsTerms([row], active, new Set([id])),
    /credit/,
  );
  assert.throws(() => checkWindowsTerms([row], active, new Set()), /scope/);
  assert.throws(
    () => checkWindowsTerms([row], new Map(), new Set()),
    /Invalid/,
  );
});

test("Windows identifiers require the exact embedded labels and cannot enter compiler units", async () => {
  const { checkWindowsMetadata } = await import("./windows-distribution.mjs");
  const root = {
    name: "gpui-pods",
    version: "0.1.0",
    source: "local",
    root: true,
  };
  const ordinary = {
    name: "unicode-ident",
    version: "1.0.27",
    source: "crates.io",
  };
  const local = new Set(["pkg:cargo/gpui-pods@0.1.0"]);
  const input = {
    active: new Map([["pkg:cargo/unicode-ident@1.0.27", ""]]),
    runtime: local,
    local,
  };
  const entries = Object.entries(policy.identifiers).map(([id, { label }]) => {
    const [name, version] = decodeURIComponent(id.slice(10)).split("@");
    return {
      name,
      version,
      source: "crates.io",
      kind: label === "build" ? "build" : undefined,
    };
  });
  const packages = [root, ordinary, ...entries];
  const units = [root, ordinary];
  const check = (p = packages, u = units) => checkWindowsMetadata(input, u, p);
  assert.equal(check().size, 72);
  for (const entry of [
    entries.find((e) => e.kind),
    entries.find((e) => !e.kind),
  ]) {
    assert.throws(() => check(packages.filter((p) => p !== entry)));
    assert.throws(() => check([...packages, entry]));
    assert.throws(() => check(packages, [...units, entry]));
    assert.throws(() =>
      check(
        packages.map((p) =>
          p === entry ? { ...p, kind: p.kind ? undefined : "build" } : p,
        ),
      ),
    );
  }
  assert.throws(() =>
    check([root, { ...ordinary, kind: "build" }, ...entries]),
  );
  assert.throws(() =>
    check([{ ...root, source: "crates.io" }, ordinary, ...entries]),
  );
  assert.throws(() => check(packages, [root]));
});

test("Windows Syft requires exactly the normal labels at the portable executable", async () => {
  const { checkWindowsScan } = await import("./windows-distribution.mjs");
  const row = {
    type: "library",
    name: "gpui-pods",
    version: "0.1.0",
    purl: "pkg:cargo/gpui-pods@0.1.0",
    properties: [
      { name: "syft:location:0:path", value: "\\portable\\kubecmdr.exe" },
      {
        name: "syft:package:foundBy",
        value: "cargo-auditable-binary-cataloger",
      },
    ],
  };
  const check = (rows) => checkWindowsScan(rows, new Set([row.purl]));
  check([row]);
  for (const rows of [
    [],
    [row, row],
    [{ ...row, name: "other" }],
    [{ ...row, properties: [] }],
    [
      {
        ...row,
        properties: [
          { ...row.properties[0], value: "/installer/kubecmdr-setup.exe" },
          row.properties[1],
        ],
      },
    ],
    [row, { ...row, purl: "pkg:cargo/extra@1" }],
  ])
    assert.throws(() => check(rows));
});

test("only signed tags report verified targets and unsigned PRs are isolated", async () => {
  const { windowsScanTargets } = await import("./windows-supply.mjs");
  const revision = "2".repeat(40);
  const tag = {
    GITHUB_SHA: revision,
    GITHUB_ACTIONS: "true",
    GITHUB_REPOSITORY: "dadasco/kubecmdr",
    RUNNER_OS: "Windows",
    RUNNER_ARCH: "X64",
    RUNNER_ENVIRONMENT: "github-hosted",
    GITHUB_EVENT_NAME: "push",
    ARTIFACT_KIND: "signed",
    GITHUB_REF_TYPE: "tag",
    GITHUB_REF: "refs/tags/v1.0.0",
  };
  const check = (env) => windowsScanTargets(env, revision, "1.0.0");
  const pr = {
    ...tag,
    GITHUB_EVENT_NAME: "pull_request",
    GITHUB_REF: "refs/pull/42/merge",
    GITHUB_REF_TYPE: "branch",
    ARTIFACT_KIND: "unsigned",
  };
  assert.deepEqual(check(tag), { verifiedTargets: [policy.target] });
  assert.deepEqual(check(pr), {
    ciTargets: [policy.target],
    verifiedTargets: [],
  });
  for (const key of Object.keys(tag))
    assert.throws(() => check({ ...tag, [key]: "wrong" }));
  for (const kind of ["unsigned", "self-signed", "signed"])
    assert.throws(() =>
      check({
        ...pr,
        GITHUB_EVENT_NAME: "workflow_dispatch",
        GITHUB_REF: "refs/heads/main",
        ARTIFACT_KIND: kind,
      }),
    );
  assert.throws(() => check({ ...pr, ARTIFACT_KIND: "signed" }));
});
