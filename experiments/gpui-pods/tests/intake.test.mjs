import assert from "node:assert/strict";
import test from "node:test";
import { libraryRule } from "../../../scripts/compiler.mjs";
import { intakeApprovals, reviewGraph } from "./intake.mjs";

const source = "registry+https://github.com/rust-lang/crates.io-index";
const pkg = (name, version = "1.0.0") => ({
  name,
  version,
  source,
  checksum: "b".repeat(64),
});
const root = { name: "gpui-pods", version: "0.1.0" };
const line = "gpui-pods v0.1.0 (/private/profile)\n";
const reviewed = { integrity: "b".repeat(64) };

test("GPUI intake checks build units, deduplicates Cargo repeats and omits local paths", () => {
  const crates = [
    root,
    pkg("macro"),
    pkg("lib", "1.0.0+build"),
    pkg("unrelated"),
  ];
  const approvals = { "pkg:cargo/lib@1.0.0%2Bbuild": reviewed };
  const graph =
    line +
    "macro v1.0.0 (proc-macro)\r\nlib v1.0.0+build\nmacro v1.0.0 (proc-macro) (*)\n";
  assert.deepEqual(reviewGraph(crates, graph, approvals), {
    registryPackages: 2,
    missing: ["pkg:cargo/macro@1.0.0"],
    mismatch: [],
    restricted: [],
    held: [],
  });
});

test("library intake checks every occurrence and keeps the limited scope visible", () => {
  const approvals = intakeApprovals();
  for (const [id, record] of Object.entries(approvals)) {
    if (record.scope !== "gpui-library") continue;
    const [name, version] = id.slice(10).split("@");
    const crates = [
      root,
      { ...pkg(name, version), checksum: record.integrity },
    ];
    const start = name + " v" + version;
    const graph = line + start + " features=" + libraryRule(id).features + "\n";
    assert.deepEqual(reviewGraph(crates, graph, approvals).libraryOnly, [id]);
    for (const extra of [
      "",
      " features=test-support (*)",
      " features=scaler_test",
      " (proc-macro)",
    ]) {
      assert.deepEqual(
        reviewGraph(crates, graph + start + extra, approvals).restricted,
        [id],
      );
    }
  }
});

test("vte intake covers only the reviewed parser features in every build unit", () => {
  const crates = [root, pkg("vte", "0.15.0")];
  const id = "pkg:cargo/vte@0.15.0";
  const approvals = { [id]: reviewed };
  const graph = line + "vte v0.15.0 features=default,std\n";
  assert.deepEqual(reviewGraph(crates, graph, approvals).mismatch, []);
  for (const extra of [
    " features=ansi,default,std (*)",
    "",
    " features=other",
  ]) {
    assert.deepEqual(
      reviewGraph(crates, graph + "vte v0.15.0" + extra, approvals).mismatch,
      [id],
    );
  }
});

test("inventory-only dependencies are restricted even when only used during a build", () => {
  for (const [name, version] of [
    ["av1-grain", "0.2.5"],
    ["av-scenechange", "0.14.1"],
    ["mac-notification-sys", "0.6.16"],
    ["rav1e", "0.8.1"],
    ["v_frame", "0.3.9"],
  ]) {
    const id = "pkg:cargo/" + name + "@" + version;
    const crates = [root, pkg(name, version)];
    const graph = line + name + " v" + version;
    assert.deepEqual(reviewGraph(crates, graph, {}).missing, [id]);
    assert.deepEqual(
      reviewGraph(crates, graph, { [id]: reviewed }).restricted,
      [id],
    );
    assert.deepEqual(
      reviewGraph(crates, graph + " (proc-macro)", { [id]: reviewed })
        .restricted,
      [id],
    );
    assert.deepEqual(
      reviewGraph(crates, graph, { [id]: { integrity: "a".repeat(64) } })
        .mismatch,
      [id],
    );
  }
});

test("restricted and held packages remain flagged even with matching checksums", () => {
  const crates = [
    root,
    pkg("objc2-core-text", "0.3.2"),
    pkg("objc2", "0.6.5"),
    pkg("changed"),
  ];
  const result = reviewGraph(
    crates,
    line + "objc2-core-text v0.3.2\nobjc2 v0.6.5\nchanged v1.0.0",
    {
      "pkg:cargo/objc2-core-text@0.3.2": reviewed,
      "pkg:cargo/objc2@0.6.5": reviewed,
      "pkg:cargo/changed@1.0.0": { integrity: "a".repeat(64) },
    },
  );
  assert.deepEqual(result.restricted, ["pkg:cargo/objc2-core-text@0.3.2"]);
  assert.deepEqual(result.held, ["pkg:cargo/objc2@0.6.5"]);
  assert.deepEqual(result.mismatch, ["pkg:cargo/changed@1.0.0"]);
});

test("GPUI intake rejects an unrelated or incomplete graph and ambiguous packages", () => {
  const dep = pkg("sample");
  for (const [packages, graph] of [
    [[root], line],
    [[root, dep], "sample v1.0.0"],
    [[root, dep], line + "unknown v0.0.1"],
    [[root, dep], line + "invalid"],
    [[root, dep, dep], line + "sample v1.0.0"],
    [[root, { ...dep, source: "git+example" }], line + "sample v1.0.0"],
  ])
    assert.throws(() => reviewGraph(packages, graph, {}));
});

test("the MPL build tool decision does not extend to other crates or versions", () => {
  const license = "MPL-2.0";
  const entry = { ...reviewed, license, selected: license };
  for (const id of ["pkg:cargo/cbindgen@0.28.1", "pkg:cargo/dwrote@0.11.5"]) {
    assert.throws(
      () =>
        intakeApprovals(undefined, {
          allowed: [license],
          approvals: { [id]: entry },
        }),
      /Invalid GPUI intake record/,
    );
  }
});

test("preview intake adds exact versions without granting other versions or changed archives", () => {
  const approvals = intakeApprovals();
  const vt = approvals["pkg:cargo/vt100@0.16.2"];
  assert.equal(vt.selected, "MIT");
  const original = { ...pkg("vt100", "0.16.2"), checksum: vt.integrity };
  const next = pkg("vt100", "0.16.3");
  const graph = line + "vt100 v0.16.2\nvt100 v0.16.3";
  const result = reviewGraph([root, original, next], graph, approvals);
  assert.deepEqual(result.missing, ["pkg:cargo/vt100@0.16.3"]);
  assert.deepEqual(result.mismatch, []);
  const changed = { ...original, checksum: "0".repeat(64) };
  assert.deepEqual(
    reviewGraph([root, changed, next], graph, approvals).mismatch,
    ["pkg:cargo/vt100@0.16.2"],
  );
});

test("additional declarations are limited to reviewed GPUI versions and alternatives", () => {
  const id = "pkg:cargo/self_cell@1.3.0";
  const policy = { allowed: ["Apache-2.0 OR GPL-2.0-only"], approvals: {} };
  const entry = {
    ...reviewed,
    license: policy.allowed[0],
    selected: "Apache-2.0",
  };
  const check = (key, value) =>
    intakeApprovals(
      { allowed: [], approvals: {} },
      { ...policy, approvals: { [key]: value } },
    );
  assert.equal(check(id, entry)[id].selected, "Apache-2.0");
  assert.throws(
    () => check(id, { ...entry, selected: "GPL-2.0-only" }),
    /Invalid GPUI/,
  );
  assert.throws(
    () => check("pkg:cargo/self_cell@1.3.1", entry),
    /Invalid GPUI/,
  );
  assert.throws(() => check("pkg:cargo/other@1.3.0", entry), /Invalid GPUI/);
});

test("retaining both grants requires the exact package, both text hashes and no selection", () => {
  const id = "pkg:cargo/qoi@0.4.1";
  const base = { allowed: ["MIT/Apache-2.0"], approvals: {} };
  const noticeSHA256 = {
    "LICENSE-APACHE": "a".repeat(64),
    "LICENSE-MIT": "b".repeat(64),
  };
  const both = {
    ...reviewed,
    license: base.allowed[0],
    treatment: "retain-both",
    obligations: ["Apache-2.0", "MIT"],
    noticeSHA256,
  };
  const check = (patch, key = id) =>
    intakeApprovals(base, {
      allowed: base.allowed,
      approvals: { [key]: { ...both, ...patch } },
    });
  assert.equal(check({})[id].treatment, "retain-both");
  for (const patch of [
    { selected: "MIT" },
    { obligations: ["MIT"] },
    { noticeSHA256: { "LICENSE-MIT": noticeSHA256["LICENSE-MIT"] } },
    { noticeSHA256: { ...noticeSHA256, "LICENSE-MIT": "wrong" } },
  ])
    assert.throws(() => check(patch), /Invalid GPUI/);
  assert.throws(() => check({}, "pkg:cargo/qoi@0.4.2"), /Invalid GPUI/);
});

test("a slash expression requires the reviewed archive source and digest", () => {
  const id = "pkg:cargo/etagere@0.2.15";
  const base = { allowed: ["MIT/Apache-2.0"], approvals: {} };
  const entry = {
    ...reviewed,
    license: base.allowed[0],
    selected: "MIT",
    choiceSource: "README.md",
    choiceSHA256: "c".repeat(64),
  };
  const check = (patch, key = id) =>
    intakeApprovals(base, {
      allowed: base.allowed,
      approvals: { [key]: { ...entry, ...patch } },
    });
  assert.equal(check({})[id].choiceSource, "README.md");
  for (const patch of [
    { choiceSource: "../README.md" },
    { choiceSource: "src/lib.rs" },
    { selected: "Apache-2.0" },
    { choiceSHA256: undefined },
  ])
    assert.throws(() => check(patch), /Invalid GPUI/);
  assert.throws(() => check({}, "pkg:cargo/etagere@0.2.16"), /Invalid GPUI/);
});

test("preview records cannot replace main, grant restricted use or invent alternatives", () => {
  const base = {
    allowed: ["MIT", "MIT OR Apache-2.0"],
    approvals: { "pkg:cargo/existing@1": reviewed },
  };
  const entry = { ...reviewed, license: "MIT OR Apache-2.0", selected: "MIT" };
  for (const [id, record] of [
    ["pkg:cargo/existing@1", entry],
    ["pkg:cargo/objc2@0.6.5", entry],
    ["pkg:cargo/objc2-core-text@0.3.2", entry],
    ["pkg:npm/unrelated@1", entry],
    ["pkg:cargo/new@1", { ...entry, scope: "npm-dev" }],
    ["pkg:cargo/new@1", { ...entry, selected: "Apache-2.0" }],
    ["pkg:cargo/new@1", { ...entry, license: "MIT/Apache-2.0" }],
  ]) {
    assert.throws(
      () =>
        intakeApprovals(base, {
          allowed: base.allowed,
          approvals: { [id]: record },
        }),
      /Invalid GPUI intake/,
    );
  }
  assert.deepEqual(Object.keys(base.approvals), ["pkg:cargo/existing@1"]);
});
