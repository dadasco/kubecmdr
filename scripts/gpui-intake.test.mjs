import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import { parse } from "smol-toml";
import { macosDistributionHolds, scopes } from "./restrictions.mjs";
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
    "cd418cd5e506e905c00e93a7807b5eab6c52e56e",
  );
  assert.equal(preview.reviewedOn, "2026-12-20");
  // Catch a substitution that preserves the totals but changes the reviewed set.
  assert.equal(
    createHash("sha256")
      .update(JSON.stringify(preview.approvals))
      .digest("hex"),
    "af95e16ef98e0378cc7a720a76464dca02263dae1a452e4422e0dcbbd201497d",
  );
  const counts = {};
  const declarations = new Set();
  for (const [id, entry] of Object.entries(preview.approvals)) {
    assert.equal(root.approvals[id], undefined, id);
    assert.ok(!scopes.has(id) && !macosDistributionHolds.includes(id), id);
    assert.ok(root.allowed.includes(entry.license), id);
    const alternatives = entry.license.split(" OR ");
    const selected = alternatives.includes("MIT") ? "MIT" : entry.license;
    assert.ok(alternatives.includes(selected), id);
    assert.match(locked.get(id), /^[a-f0-9]{64}$/, id);
    assert.deepEqual(
      entry,
      { license: entry.license, selected, integrity: locked.get(id) },
      id,
    );
    counts[selected] = (counts[selected] ?? 0) + 1;
    declarations.add(entry.license);
  }
  assert.deepEqual(preview.allowed, [...declarations].sort());
  assert.deepEqual(counts, {
    MIT: 169,
    "Apache-2.0": 12,
    "BSD-3-Clause": 6,
    "BSD-2-Clause": 1,
    "Unicode-3.0": 4,
    Zlib: 1,
  });
});

test("GPUI supplements match their exact archive and preserve every referenced document", () => {
  // Bind the credits and upstream revisions as well as the document bytes.
  assert.equal(
    createHash("sha256").update(JSON.stringify(catalog)).digest("hex"),
    "fd64e4817c9df2143f873070a14c0dc5f9111afad2fcc07455d3a2feb04e2380",
  );
  const credits = loadAttributions(catalog);
  assert.equal(Object.keys(credits).length, 90);
  const documents = new Set();
  for (const [id, row] of Object.entries(credits)) {
    const approval = preview.approvals[id];
    assert.equal(row.integrity, approval.integrity, id);
    assert.equal(row.license, approval.license, id);
    for (const doc of row.documents ?? []) documents.add(doc.sha256);
    if (row.notice)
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
