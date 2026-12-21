import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import {
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { cargoOptions } from "./intake.mjs";
import test from "node:test";
import { inventory, stagePreviewSources } from "./inventory.mjs";

const bytes = Buffer.from("pinned archive");
const integrity = createHash("sha256").update(bytes).digest("hex");
const source = "registry+https://github.com/rust-lang/crates.io-index";
const pkg = (name) => ({
  name,
  version: "1.2.3+build",
  checksum: integrity,
  source,
});
const root = { name: "gpui-pods", version: "0.1.0" };
const packages = [root, pkg("normal"), pkg("tool"), pkg("unused")];
const metadata = packages.map((p) => ({
  ...p,
  license: "MIT",
  targets: [],
  manifest_path: "/private/home/Cargo.toml",
}));
const normal = "gpui-pods v0.1.0 (/private/home)\nnormal v1.2.3+build";
const graphs = {
  target: { normal, full: normal + "\ntool v1.2.3+build (proc-macro)" },
};
const input = {
  packages,
  metadata,
  graphs,
  approvals: {
    "pkg:cargo/normal@1.2.3%2Bbuild": { license: "MIT", integrity },
  },
  archive: () => bytes,
};

test("inventory includes inactive crates and separates normal and build graphs without leaking paths", () => {
  const report = inventory(input);
  assert.equal(report.components.length, 3);
  const [lib, tool, unused] = report.components;
  assert.equal(lib.purl, "pkg:cargo/normal@1.2.3%2Bbuild");
  assert.deepEqual(lib.hashes, [{ alg: "SHA-256", content: integrity }]);
  assert.deepEqual(lib.licenses, [{ license: { name: "MIT" } }]);
  assert.deepEqual(lib.properties, [
    { name: "kubecmdr:intake", value: "matching-record" },
    { name: "kubecmdr:target", value: "normal" },
  ]);
  assert.equal(tool.properties[1].value, "build-only");
  assert.deepEqual(unused.properties, [
    { name: "kubecmdr:intake", value: "missing" },
  ]);
  assert.ok(!JSON.stringify(report).includes("/private"));
});

test("preview lockfile restrictions remain distinct from an active approval", () => {
  for (const [name, version] of [
    ["av1-grain", "0.2.5"],
    ["av-scenechange", "0.14.1"],
    ["mac-notification-sys", "0.6.16"],
    ["rav1e", "0.8.1"],
    ["v_frame", "0.3.9"],
  ]) {
    const dep = { ...pkg(name), version };
    const id = "pkg:cargo/" + name + "@" + version;
    const license = "BSD-2-Clause";
    const report = inventory({
      ...input,
      packages: [...packages, dep],
      metadata: [...metadata, { ...dep, license, targets: [] }],
      approvals: { ...input.approvals, [id]: { license, integrity } },
    });
    assert.deepEqual(report.components.at(-1).properties, [
      { name: "kubecmdr:intake", value: "lockfile-only" },
    ]);
  }
});

test("inventory rejects drift in inactive archives, metadata, sources and graph coverage", () => {
  for (const patch of [
    { archive: (p) => (p.name === "unused" ? Buffer.from("changed") : bytes) },
    { metadata: metadata.slice(0, -1) },
    { metadata: metadata.concat(metadata[1]) },
    {
      metadata: metadata.map((p) =>
        p.name === "unused" ? { ...p, source: "git+other" } : p,
      ),
    },
    ...[{ name: "kubecmdr-unknown", version: "1" }, pkg("../unknown")].map(
      (extra) => ({
        packages: [...packages, extra],
        metadata: [...metadata, extra],
      }),
    ),
    { graphs: { target: { normal: graphs.target.full, full: normal } } },
  ])
    assert.throws(() => inventory({ ...input, ...patch }));
});

test("policy license drift is a mismatch even if the checksum matches", () => {
  const changed = metadata.map((p) => ({ ...p, license: "ISC" }));
  assert.equal(
    inventory({ ...input, metadata: changed }).components[0].properties[0]
      .value,
    "mismatch",
  );
});

test("scope mismatches cannot hide restricted crates or override an Apple hold", () => {
  const restricted = { ...pkg("objc2-core-text"), version: "0.3.2" };
  const held = { ...pkg("objc2"), version: "0.6.5" };
  const record = { integrity, license: "MIT" };
  const approvals = {
    "pkg:cargo/objc2-core-text@0.3.2": record,
    "pkg:cargo/objc2@0.6.5": record,
  };
  const rows = () =>
    inventory({
      ...input,
      packages: [...packages, restricted, held],
      metadata: [
        ...metadata,
        ...[restricted, held].map((p) => ({
          ...p,
          license: "MIT",
          targets: [],
        })),
      ],
      approvals,
    })
      .components.slice(-2)
      .map((c) => c.properties[0].value);
  // The synthetic archive does not match the real hold pin.
  assert.deepEqual(rows(), ["mismatch", "mismatch"]);
  approvals["pkg:cargo/objc2-core-text@0.3.2"] = {
    ...record,
    scope: "lockfile-only",
  };
  assert.deepEqual(rows(), ["lockfile-only", "mismatch"]);
});

test("Cargo and the archive reader share the caller's relative cache", () => {
  const env = { CARGO_HOME: "target/cache" };
  assert.equal(cargoOptions(env).env.CARGO_HOME, resolve("target/cache"));
  assert.equal(env.CARGO_HOME, "target/cache");
});

test("MPL source staging includes build-only and inactive versions with their verified hashes", (t) => {
  const temp = mkdtempSync(join(tmpdir(), "gpui-mpl-"));
  t.after(() => rmSync(temp, { recursive: true, force: true }));
  const report = inventory({
    ...input,
    metadata: metadata.map((m) =>
      ["tool", "unused"].includes(m.name) ? { ...m, license: "MPL-2.0" } : m,
    ),
  });
  const filename = (name) => name + "-1.2.3+build.crate";
  for (const name of ["tool", "unused"])
    writeFileSync(join(temp, filename(name)), bytes);
  const out = stagePreviewSources(report, temp, temp);
  const sources = join(out, "MPL-SOURCES");
  assert.deepEqual(
    readFileSync(join(sources, "SHA256SUMS"), "utf8").trim().split("\n"),
    ["tool", "unused"].map((n) => integrity + "  " + filename(n)),
  );
  assert.match(
    readFileSync(join(sources, "LICENSE.txt"), "utf8"),
    /Mozilla Public License/,
  );
  writeFileSync(join(temp, filename("unused")), "changed");
  const prior = readdirSync(temp);
  assert.throws(() => stagePreviewSources(report, temp, temp), /checksum/);
  assert.deepEqual(readdirSync(temp), prior);
});
