import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import { parse } from "smol-toml";
import { macosDistributionHolds, scopes } from "./restrictions.mjs";
import {
  reviewGraph,
  intakeChoice,
  intakeApprovals,
} from "../experiments/gpui-pods/tests/intake.mjs";
import {
  findings,
  previewNoticeFindings,
  loadAttributions,
} from "./supply.mjs";

const json = (path) => JSON.parse(readFileSync(path));
const root = json("policy/dependencies.json");
const preview = json("policy/gpui-intake/dependencies.json");
const catalog = json("policy/gpui-intake/attributions.json");

test("GPUI intake is limited to the reviewed preview archives and explicit terms", () => {
  const locked = new Map(
    parse(readFileSync("experiments/gpui-pods/Cargo.lock", "utf8"))
      .package.filter(
        (p) =>
          p.source === "registry+https://github.com/rust-lang/crates.io-index",
      )
      .map((p) => [
        "pkg:cargo/" + p.name + "@" + encodeURIComponent(p.version),
        p.checksum,
      ]),
  );
  assert.equal(
    preview.reviewedRevision,
    "a1b017e18da1dcd9520ead81611ba802a9a1e3e8",
  );
  assert.equal(preview.reviewedOn, "2026-12-20");
  // Catch a substitution that preserves the totals but changes the reviewed set.
  assert.equal(
    createHash("sha256")
      .update(JSON.stringify(preview.approvals))
      .digest("hex"),
    "d936ca313c2b4dbb93636d10f7d9124bc0663748ebb9579f2aa8c6ab2352e74b",
  );
  intakeApprovals(root, preview);
  const counts = {};
  const declarations = new Set();
  for (const [id, entry] of Object.entries(preview.approvals)) {
    assert.equal(root.approvals[id], undefined, id);
    assert.ok(!scopes.has(id) && !macosDistributionHolds.includes(id), id);
    declarations.add(entry.license);
    assert.equal(entry.integrity, locked.get(id), id);
    if (entry.scope === "gpui-inventory") {
      counts[entry.selected] = (counts[entry.selected] ?? 0) + 1;
      continue;
    }
    if (entry.scope === "gpui-library") {
      assert.ok(
        [
          "pkg:cargo/gpui@0.3.0",
          "pkg:cargo/winnow@0.7.15",
          "pkg:cargo/read-fonts@0.41.0",
          "pkg:cargo/read-fonts@0.47.0",
          "pkg:cargo/read-fonts@0.37.0",
        ].includes(id),
      );
      counts[entry.selected] = (counts[entry.selected] ?? 0) + 1;
      continue;
    }
    if (entry.treatment === "retain-both") {
      counts.both = (counts.both ?? 0) + 1;
      continue;
    }
    if (entry.choiceSource) {
      assert.equal(entry.selected, "MIT");
      if (id === "pkg:cargo/svg_fmt@0.4.5")
        assert.equal(entry.choiceSource, "repository-root/LICENSE");
      else assert.ok(["README.md", "src/lib.rs"].includes(entry.choiceSource));
      counts.MIT = (counts.MIT ?? 0) + 1;
      continue;
    }
    const alternatives = entry.license.split(" OR ");
    const selected = intakeChoice(id, entry.license, root.allowed);
    assert.ok(alternatives.includes(selected), id);
    assert.match(locked.get(id), /^[a-f0-9]{64}$/, id);
    assert.deepEqual(
      entry,
      { license: entry.license, selected, integrity: locked.get(id) },
      id,
    );
    counts[selected] = (counts[selected] ?? 0) + 1;
  }
  assert.deepEqual(preview.allowed, [...declarations].sort());
  assert.deepEqual(counts, {
    MIT: 226,
    "Apache-2.0": 25,
    "BSD-3-Clause": 9,
    "BSD-2-Clause": 4,
    "Unicode-3.0": 4,
    Zlib: 2,
    "MPL-2.0": 2,
    "MIT AND NCSA": 1,
    both: 4,
  });
});

test("library intake cannot become an unrestricted record or change archive", () => {
  for (const [id, entry] of Object.entries(preview.approvals)) {
    if (entry.scope !== "gpui-library") continue;
    const { scope, ...unscoped } = entry;
    for (const record of [
      unscoped,
      { ...entry, scope: "npm-dev" },
      { ...entry, integrity: "f".repeat(64) },
      { ...entry, selected: "BSD-2-Clause" },
    ])
      assert.throws(
        () =>
          intakeApprovals(root, { ...preview, approvals: { [id]: record } }),
        /Invalid GPUI/,
      );
  }
});

test("inventory decisions cannot be promoted by removing or changing their scope", () => {
  for (const [id, entry] of Object.entries(preview.approvals)) {
    if (entry.scope !== "gpui-inventory") continue;
    const { scope, ...unscoped } = entry;
    const [name, version] = id.slice(10).split("@");
    const source = "registry+https://github.com/rust-lang/crates.io-index";
    const crates = [
      { name: "gpui-pods", version: "0.1.0" },
      { name, version, source, checksum: entry.integrity },
    ];
    const graph = "gpui-pods v0.1.0\n" + name + " v" + version;
    assert.deepEqual(reviewGraph(crates, graph, preview.approvals).restricted, [
      id,
    ]);
    for (const record of [
      unscoped,
      { ...entry, scope: "gpui-library" },
      { ...entry, selected: "invalid" },
    ])
      assert.throws(
        () =>
          intakeApprovals(root, { ...preview, approvals: { [id]: record } }),
        /Invalid GPUI/,
      );
  }
});

test("the libfuzzer inventory preserves both declared terms and the LLVM exception", () => {
  const id = "pkg:cargo/libfuzzer-sys@0.4.13";
  const entry = preview.approvals[id];
  assert.equal(root.approvals[id], undefined);
  for (const omit of entry.obligations) {
    const record = {
      ...entry,
      obligations: entry.obligations.filter((x) => x !== omit),
    };
    assert.throws(
      () => intakeApprovals(root, { ...preview, approvals: { [id]: record } }),
      /Invalid GPUI/,
    );
  }
});

test("the EGL inventory exception requires the original README grant", () => {
  const id = "pkg:cargo/khronos-egl@6.0.0";
  const entry = preview.approvals[id];
  assert.equal(entry.selected, "Apache-2.0");
  for (const patch of [
    { choiceSHA256: "0".repeat(64) },
    { choiceSource: "src/lib.rs" },
    { selected: "MIT" },
  ])
    assert.throws(
      () =>
        intakeApprovals(root, {
          ...preview,
          approvals: { [id]: { ...entry, ...patch } },
        }),
      /Invalid GPUI/,
    );
});

test("the svg_fmt exception requires the exact package and repository MIT notice", () => {
  const id = "pkg:cargo/svg_fmt@0.4.5";
  const entry = preview.approvals[id];
  const credit = loadAttributions(catalog)[id];
  assert.equal(root.approvals[id], undefined);
  const errors = (key, record, notice = credit.notice) =>
    findings(
      [{ ...credit, id: key, integrity: record.integrity, notice }],
      [],
      { ...preview, approvals: { [key]: record } },
      preview.reviewedOn,
    );
  assert.deepEqual(errors(id, entry), []);
  assert.match(
    errors(id, entry, "unverified notice").join(" "),
    /mismatched package approval/,
  );
  for (const [key, patch] of [
    ["pkg:cargo/svg_fmt@0.4.6", {}],
    [id, { choiceSource: "README.md" }],
    [id, { choiceSHA256: "b".repeat(64) }],
    [id, { integrity: "a".repeat(64) }],
    [id, { selected: "Apache-2.0" }],
  ]) {
    const record = { ...entry, ...patch };
    assert.throws(
      () => intakeApprovals(root, { ...preview, approvals: { [key]: record } }),
      /Invalid GPUI/,
    );
    assert.match(errors(key, record).join(" "), /mismatched package approval/);
  }
});

test("only the exact float-ord archive and its README support the spaced alternative", () => {
  const id = "pkg:cargo/float-ord@0.3.2";
  const entry = preview.approvals[id];
  assert.equal(entry.license, "MIT / Apache-2.0");
  assert.ok(!root.allowed.includes(entry.license));
  assert.equal(root.approvals[id], undefined);
  const check = (key, patch) => {
    const record = { ...entry, ...patch };
    const policy = { ...preview, approvals: { [key]: record } };
    const row = {
      ...record,
      id: key,
      attribution: "Example",
      notice: "Example notice",
    };
    return {
      intake: () => intakeApprovals(root, policy),
      errors: findings([row], [], policy, preview.reviewedOn),
    };
  };
  assert.deepEqual(check(id, {}).errors, []);
  for (const [key, patch] of [
    ["pkg:cargo/float-ord@0.3.3", {}],
    [id, { choiceSource: "src/lib.rs" }],
    [id, { choiceSHA256: "a".repeat(64) }],
    [id, { integrity: "b".repeat(64) }],
    [id, { selected: "Apache-2.0" }],
  ]) {
    const { intake, errors } = check(key, patch);
    assert.throws(intake, /Invalid GPUI/);
    assert.match(errors.join(" "), /mismatched package approval/);
  }
});

test("GPUI supplements match their exact archive and preserve every referenced document", () => {
  // Bind the credits and upstream revisions as well as the document bytes.
  assert.equal(
    createHash("sha256").update(JSON.stringify(catalog)).digest("hex"),
    "84e85e1f67a48478925457f618c25657e11c53425185ba2ef00aff464f4458f4",
  );
  const credits = loadAttributions(catalog);
  assert.equal(Object.keys(credits).length, 174);
  const documents = new Set();
  for (const [id, row] of Object.entries(credits)) {
    const approval = preview.approvals[id];
    assert.equal(row.integrity, approval.integrity, id);
    assert.equal(row.license, approval.license, id);
    for (const doc of row.documents ?? []) documents.add(doc.sha256);
    if (approval.scope) {
      if (row.notice)
        assert.deepEqual(
          previewNoticeFindings([{ id, ...row }], preview, preview.reviewedOn),
          [],
          id,
        );
      assert.match(
        findings([{ id, ...row }], [], preview, preview.reviewedOn).join(" "),
        /mismatched package approval/,
      );
    } else if (approval.treatment === "retain-both") {
      // A supplemental credit cannot replace either original license file.
      assert.match(
        findings([{ id, ...row }], [], preview, preview.reviewedOn).join(" "),
        /missing or mismatched package approval/,
      );
    } else if (row.notice)
      assert.deepEqual(
        findings([{ id, ...row }], [], preview, preview.reviewedOn),
        [],
        id,
      );
  }
  assert.deepEqual(documents, new Set(Object.keys(catalog.documents)));
  assert.match(
    credits["pkg:cargo/lyon_path@1.0.19"].notice,
    /Permission is hereby granted/,
  );
  assert.match(
    credits["pkg:cargo/zed-font-kit@0.3.0"].attribution,
    /Pathfinder Project Developers/,
  );
});

test("SDK evidence cannot approve a package or hide archive drift", () => {
  const catalog = json("policy/gpui-intake/sdk-holds.json");
  assert.equal(
    createHash("sha256").update(JSON.stringify(catalog)).digest("hex"),
    "24c98401a4ef390820ef22a637b571bbb50169bf4e49be181f83ba5e20f430fa",
  );
  const entries = Object.entries(loadAttributions(catalog));
  assert.equal(entries.length, 13);
  const packages = parse(
    readFileSync("experiments/gpui-pods/Cargo.lock", "utf8"),
  ).package;
  const used = new Set();
  const approvals = intakeApprovals();
  for (const [id, entry] of entries) {
    const [name, version] = id.slice(10).split("@");
    const pkg = packages.find((p) => p.name === name && p.version === version);
    assert.equal(pkg.checksum, entry.integrity);
    assert.equal(approvals[id], undefined);
    assert.ok(!scopes.has(id) && !macosDistributionHolds.includes(id));
    assert.equal(entry.selected, undefined);
    assert.ok(entry.hold.trim());
    for (const document of entry.documents ?? []) used.add(document.sha256);
    const graph = "gpui-pods v1\n" + name + " v" + version;
    const check = (p) =>
      reviewGraph([{ name: "gpui-pods", version: "1" }, p], graph, {
        [id]: entry,
      });
    assert.deepEqual(check(pkg).held, [id]);
    assert.deepEqual(check({ ...pkg, checksum: "0".repeat(64) }).mismatch, [
      id,
    ]);
    const forged = {
      ...preview,
      approvals: {
        [id]: { license: "MIT", selected: "MIT", integrity: pkg.checksum },
      },
    };
    assert.throws(() => intakeApprovals(root, forged), /Invalid GPUI intake/);
  }
  assert.deepEqual(used, new Set(Object.keys(catalog.documents)));
});
