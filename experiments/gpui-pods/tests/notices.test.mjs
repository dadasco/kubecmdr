import assert from "node:assert/strict";
import { extraction } from "../../../scripts/ci-tool.mjs";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { verifyDeclaration } from "./inventory.mjs";
import {
  decodeExtraNotice,
  previewNotices,
  sdkHoldNotices,
  sharedAppleNotices,
} from "./notices.mjs";

test("only the reviewed rav1e patent file uses Windows-1252", () => {
  const pkg = "pkg:cargo/rav1e@0.8.1";
  const bytes = Buffer.from([0x93, 65, 0x94]);
  assert.equal(decodeExtraNotice(pkg, "PATENTS", bytes), "“A”");
  for (const [other, name] of [
    ["pkg:cargo/rav1e@0.8.2", "PATENTS"],
    [pkg, "nested/PATENTS"],
    [pkg, "AUTHORS"],
  ]) {
    assert.equal(decodeExtraNotice(other, name, Buffer.from("“A”")), "“A”");
    assert.throws(() => decodeExtraNotice(other, name, bytes));
  }
});

test("media inventory requires the reviewed patent text for each exact package", () => {
  const review = (file) =>
    JSON.parse(
      readFileSync(
        new URL("../../../policy/gpui-intake/" + file, import.meta.url),
      ),
    );
  const reviewed = review("attributions.json");
  const policy = review("dependencies.json");
  for (const [name, version] of [
    ["av1-grain", "0.2.5"],
    ["av-scenechange", "0.14.1"],
    ["rav1e", "0.8.1"],
    ["v_frame", "0.3.9"],
  ]) {
    const key = "pkg:cargo/" + name + "@" + version;
    const credit = reviewed.packages[key];
    const dep = {
      name,
      version,
      checksum: credit.integrity,
      source: "registry+https://github.com/rust-lang/crates.io-index",
    };
    // Other valid supplements must not stand in for the required document.
    const documents = credit.documents.filter(
      (doc) => !doc.source.includes("/PATENTS"),
    );
    const catalog = {
      documents: reviewed.documents,
      packages: { [key]: { ...credit, documents } },
    };
    assert.throws(
      () =>
        previewNotices({
          packages: [dep],
          policy,
          catalog,
          archive: () =>
            assert.fail("checked the archive before required notices"),
        }),
      /Missing AOM patent notice/,
    );
  }
});

const id = "pkg:cargo/example@1.2.3%2Btest";
function fixture(t, { license = "MIT", root = true } = {}) {
  const temp = mkdtempSync(join(tmpdir(), "gpui-notice-test-"));
  t.after(() => rmSync(temp, { recursive: true, force: true }));
  const name = "example-1.2.3+test";
  const dir = join(temp, name);
  mkdirSync(join(dir, "src"), { recursive: true });
  writeFileSync(join(dir, "src", "adapter.rs"), "// Archived credit");
  mkdirSync(join(dir, "nested"), { recursive: true });
  writeFileSync(
    join(dir, "Cargo.toml"),
    `[package]\nname="example"\nversion="1.2.3+test"\nauthors=["Example"]\nrepository="https://example.org/pkg"\n` +
      (license ? `license="${license}"\n` : ""),
  );
  writeFileSync(
    join(dir, ".cargo_vcs_info.json"),
    JSON.stringify({ git: { sha1: "a".repeat(40) }, path_in_vcs: "crate" }),
  );
  if (root) writeFileSync(join(dir, "LICENSE"), "Example license");
  writeFileSync(join(dir, "nested", "NOTICE"), "Embedded credit");
  writeFileSync(join(dir, "nested", "icon.svg.LICENSE"), "Icon terms");
  writeFileSync(join(dir, "AUTHORS"), "Zoë Example");
  writeFileSync(join(dir, "UNLICENSE"), "Alternate grant");
  writeFileSync(join(dir, "nested", "CREDITS.md"), "Additional authors");
  writeFileSync(join(dir, "nested", "CREDITS.rs"), "Not a notice");
  writeFileSync(join(dir, "README.md"), "Based on https://example.org/source");
  mkdirSync(join(dir, ".reuse"));
  writeFileSync(
    join(dir, ".reuse/dep5"),
    "Copyright: Example\r\nLicense: MIT\r\n",
  );
  const { command, cwd } = extraction(temp, name);
  const bytes = execFileSync(command, ["-czf", "-", name], { cwd });
  const integrity = createHash("sha256").update(bytes).digest("hex");
  const pkg = {
    name: "example",
    version: "1.2.3+test",
    source: "registry+https://github.com/rust-lang/crates.io-index",
    checksum: integrity,
  };
  return {
    packages: [pkg, { ...pkg, name: "unreviewed" }],
    policy: {
      reviewedBy: "Test",
      reviewedOn: "2026-01-01",
      allowed: ["MIT"],
      approvals: { [id]: { integrity, license: "MIT", selected: "MIT" } },
    },
    catalog: {
      documents: {},
      packages: {
        [id]: {
          integrity,
          license: "MIT",
          attribution: "Package authors: Example",
          source: "Cargo.toml",
        },
      },
    },
    archive: (p) => {
      assert.equal(p, pkg);
      return bytes;
    },
  };
}

test("preview notices include root, nested and catalog material only for reviewed entries", (t) => {
  const report = previewNotices(fixture(t));
  assert.ok(report.includes(id));
  assert.match(report, /Package authors: Example/);
  assert.match(report, /Example license\nnested\/NOTICE\nEmbedded credit/);
  assert.match(report, /nested\/icon\.svg\.LICENSE\nIcon terms/);
  assert.match(report, /AUTHORS\nZoë Example/);
  assert.match(report, /UNLICENSE\nAlternate grant/);
  assert.match(report, /nested\/CREDITS.md\nAdditional authors/);
  assert.doesNotMatch(report, /unreviewed|Not a notice/);
});

test("preview notices reject stale archives, missing or duplicate locks and inconsistent evidence", (t) => {
  const input = fixture(t);
  const pkg = input.packages[0];
  const entry = input.catalog.packages[id];
  for (const patch of [
    { archive: () => Buffer.from("modified") },
    { packages: [] },
    { packages: [pkg, pkg] },
    { packages: [{ ...pkg, checksum: "b".repeat(64) }] },
    { catalog: { documents: {}, packages: {} } },
    {
      catalog: {
        documents: {},
        packages: { [id]: { ...entry, license: "ISC" } },
      },
    },
    { catalog: { documents: {}, packages: { [id]: entry, extra: entry } } },
  ])
    assert.throws(() => previewNotices({ ...input, ...patch }));
});

test("a nested notice cannot replace the package license or mask declaration drift", (t) => {
  assert.throws(
    () => previewNotices(fixture(t, { root: false })),
    /missing license text/,
  );
  for (const license of [null, "Apache-2.0"])
    assert.throws(
      () => previewNotices(fixture(t, { license })),
      /declaration mismatch/,
    );
});

test("project credits must match the authors, upstream links or REUSE fields in the archive", (t) => {
  const input = fixture(t);
  const entry = input.catalog.packages[id];
  for (const [source, attribution] of [
    ["Cargo.toml (authors)", "Package authors: Example"],
    ["Cargo.toml (repository)", "Upstream project: https://example.org/pkg"],
    [
      "Cargo.toml (authors), README.md",
      "Package authors: Example\nUpstream project: https://example.org/source",
    ],
    [".reuse/dep5", "Copyright: Example"],
  ]) {
    Object.assign(entry, { source, attribution });
    assert.ok(previewNotices(input).includes(attribution));
    entry.attribution += "-wrong";
    assert.throws(() => previewNotices(input), /credit mismatch/);
  }
});

test("archive choices require the exact verified grant file and an explicit alternative", async () => {
  const { checkArchiveChoice } = await import("./notices.mjs");
  const source =
    "Licensed under either of Apache License, Version 2.0 or MIT license, at your option.";
  const digest = (s) => createHash("sha256").update(s).digest("hex");
  const choice = { choiceSource: "README.md", choiceSHA256: digest(source) };
  checkArchiveChoice(id, choice, source);
  assert.throws(
    () => checkArchiveChoice(id, choice, source + " changed"),
    /grant/,
  );
  const slash = "MIT/Apache-2.0";
  assert.throws(
    () =>
      checkArchiveChoice(id, { ...choice, choiceSHA256: digest(slash) }, slash),
    /grant/,
  );
});

test("MPL staging checks for a changed declaration even when the cache omits MPL", (t) => {
  const { packages, archive } = fixture(t, { license: "MPL-2.0" });
  const pkg = packages[0];
  const bytes = archive(pkg);
  verifyDeclaration(pkg, bytes, "MPL-2.0");
  for (const license of ["MIT", undefined])
    assert.throws(
      () => verifyDeclaration(pkg, bytes, license),
      /declaration mismatch/,
    );
});

test("held notices require matching provenance and never select terms", (t) => {
  const input = fixture(t);
  const entry = input.catalog.packages[id];
  Object.assign(entry, {
    revision: "a".repeat(40),
    path: "crate",
    hold: "SDK review",
    source: "Cargo.toml (authors)",
  });
  entry.sourceCredits = { "src/adapter.rs": ["// Archived credit"] };
  entry.upstreamCredits = [
    { credit: "Original contributor", source: "https://example.org/source" },
  ];
  const records = new Map();
  const report = sdkHoldNotices({ ...input, records });
  assert.doesNotMatch(records.get(id).notice, /SDK review/);
  assert.match(records.get(id).notice, /Original contributor/);
  assert.match(records.get(id).notice, /Archived credit/);
  assert.match(records.get(id).notice, /Example license/);
  assert.match(report, /Original contributor\nhttps:\/\/example.org\/source/);
  assert.match(report, /Archived credit/);
  for (const path of ["../outside.rs", "src/adapter.rs"]) {
    const catalog = structuredClone(input.catalog);
    catalog.packages[id].sourceCredits = { [path]: ["// Unknown credit"] };
    assert.throws(
      () => sdkHoldNotices({ ...input, catalog }),
      /Invalid source credit|Source credit mismatch/,
    );
  }
  assert.match(report, /SDK review/);
  assert.match(report, /Example license/);
  for (const change of [
    { revision: "b".repeat(40) },
    { path: "other" },
    { selected: "MIT" },
    { license: "Apache-2.0" },
    { attribution: "Changed" },
    { hold: "" },
    { upstreamCredits: [{ credit: "", source: "https://example.org/source" }] },
  ]) {
    const catalog = {
      documents: {},
      packages: { [id]: { ...entry, ...change } },
    };
    assert.throws(() => sdkHoldNotices({ ...input, catalog }));
  }
  assert.throws(() => sdkHoldNotices({ ...input, packages: [] }), /Missing/);
  assert.throws(
    () => sdkHoldNotices({ ...input, archive: () => Buffer.from("other") }),
    /checksum/,
  );
});

test("shared Apple evidence rejects replacement archives and changed lock entries", (t) => {
  const input = fixture(t);
  for (const name of ["objc2-core-graphics", "objc2-foundation"]) {
    const pkg = { ...input.packages[0], name, version: "0.3.2" };
    const review = () =>
      sharedAppleNotices({
        packages: [pkg],
        archive: () => Buffer.from("other"),
      });
    assert.throws(review, /Inconsistent shared Apple evidence/);
    const pins = JSON.parse(
      readFileSync(
        new URL(
          "../../../policy/" +
            (name === "objc2-foundation" ? "apple-hold" : "dependencies") +
            ".json",
          import.meta.url,
        ),
      ),
    );
    pkg.checksum = (pins.approvals ?? pins)[
      "pkg:cargo/" + name + "@0.3.2"
    ].integrity;
    assert.throws(review, /Archive checksum/);
  }
});
