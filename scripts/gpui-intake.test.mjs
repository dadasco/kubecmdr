import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import { parse } from "smol-toml";
import { macosDistributionHolds, scopes } from "./restrictions.mjs";
import {
  intakeChoice,
  intakeApprovals,
} from "../experiments/gpui-pods/tests/intake.mjs";
import { findings, loadAttributions } from "./supply.mjs";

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
    "4aaee0abf2e102f16e07c6b12641c0c73c0e4a59",
  );
  assert.equal(preview.reviewedOn, "2026-12-20");
  // Catch a substitution that preserves the totals but changes the reviewed set.
  assert.equal(
    createHash("sha256")
      .update(JSON.stringify(preview.approvals))
      .digest("hex"),
    "f6f48038b724f5eeb7bb2df3ae6f5fd7e0f9a06c4239e443ffb723b7dadf17b3",
  );
  intakeApprovals(root, preview);
  const counts = {};
  const declarations = new Set();
  for (const [id, entry] of Object.entries(preview.approvals)) {
    assert.equal(root.approvals[id], undefined, id);
    assert.ok(!scopes.has(id) && !macosDistributionHolds.includes(id), id);
    declarations.add(entry.license);
    assert.equal(entry.integrity, locked.get(id), id);
    if (entry.treatment === "retain-both") {
      counts.both = (counts.both ?? 0) + 1;
      continue;
    }
    if (entry.choiceSource) {
      assert.equal(entry.selected, "MIT");
      assert.ok(["README.md", "src/lib.rs"].includes(entry.choiceSource));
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
    MIT: 209,
    "Apache-2.0": 20,
    "BSD-3-Clause": 9,
    "BSD-2-Clause": 1,
    "Unicode-3.0": 4,
    Zlib: 1,
    "MPL-2.0": 1,
    both: 4,
  });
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
    "2931b005eef7d85f95c3868e7410355a4269d5fc9731fdbabc6c73b7ae76d2f2",
  );
  const credits = loadAttributions(catalog);
  assert.equal(Object.keys(credits).length, 146);
  const documents = new Set();
  for (const [id, row] of Object.entries(credits)) {
    const approval = preview.approvals[id];
    assert.equal(row.integrity, approval.integrity, id);
    assert.equal(row.license, approval.license, id);
    for (const doc of row.documents ?? []) documents.add(doc.sha256);
    if (approval.treatment === "retain-both") {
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
