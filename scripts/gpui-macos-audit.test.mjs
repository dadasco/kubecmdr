import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import {
  macRuntimeEvidence,
  checkDmgAdvisories,
  reviewMacArtwork,
  reviewMacPayload,
} from "./gpui-macos-audit.mjs";

const hash = "a".repeat(64);
const path = "/Contents/MacOS/kubecmdr-desktop";
const app = "/private/example.app";
const source = "registry+https://github.com/rust-lang/crates.io-index";
const pkg = (name, version = "1.0.0") => ({
  name,
  version,
  source,
  checksum: hash,
});
const root = { name: "gpui-pods", version: "0.1.0" };
const library = (p) => ({
  type: "library",
  name: p.name,
  version: p.version,
  purl: "pkg:cargo/" + p.name + "@" + encodeURIComponent(p.version),
  properties: [
    { name: "syft:package:foundBy", value: "cargo-auditable-binary-cataloger" },
    { name: "syft:location:0:path", value: path },
  ],
});
const apple = pkg("objc2-core-text", "0.3.2");
const extra = pkg("nom", "8.0.0");
const component = library(apple);
function fixture() {
  return structuredClone({
    app,
    sha256: hash,
    components: [
      library(root),
      component,
      {
        type: "file",
        name: app + path,
        hashes: [{ alg: "SHA-256", content: hash }],
      },
    ],
    packages: [root, apple, extra, pkg("build-script")],
    runtime: new Set([component.purl]),
    units: [
      { id: component.purl, kind: "lib" },
      { id: library(pkg("build-script")).purl, kind: "custom-build" },
    ],
  });
}
test("macOS payload separates compiler units, runtime metadata and extra identifiers", () => {
  const input = fixture();
  input.components.push(library(extra));
  const report = reviewMacPayload(input);
  assert.deepEqual(report.metadataOnly, [library(extra).purl]);
  assert.deepEqual(report.controlledMetadataOnly, report.metadataOnly);
  assert.deepEqual(report.observed, [library(extra).purl, component.purl]);
  assert.deepEqual(report.activeControls, [component.purl]);
});
test("macOS evidence rejects wrong binaries, misplaced records, missing roots and incomplete coverage", () => {
  for (const patch of [
    (i) => i.components.pop(),
    (i) => i.components.shift(),
    (i) => i.components.splice(1, 1),
    (i) => i.components.push(component),
    (i) => i.components.push(library(pkg("unlocked"))),
    (i) => (i.components[1].name = "substitution"),
    (i) => (i.components[1].properties[1].value = "/other"),
    (i) => (i.components[1].properties[0].value = "fixture"),
    (i) => i.components[1].properties.push(i.components[1].properties[1]),
    (i) => (i.components[2].name = "/other"),
    (i) => (i.sha256 = "0".repeat(64)),
    (i) => i.units.shift(),
    (i) => i.components.push({ type: "file", name: "unexpected" }),
  ]) {
    const input = fixture();
    patch(input);
    assert.throws(() => reviewMacPayload(input));
  }
});

import { scanMacApp } from "./supply.mjs";
test("a local Syft archive must match the pinned platform digest before extraction", async () => {
  await assert.rejects(
    scanMacApp(app, "does-not-exist", import.meta.filename),
    /checksum failure|Unsupported scanner platform/,
  );
});

test("the DMG includes every reviewed SVG, the icon and the Lucide and Feather notices", () => {
  const read = readFileSync;
  const icon = read("src-tauri/icons/icon.icns");
  const payload = {
    hashes: {
      "Contents/Resources/icon.icns": createHash("sha256")
        .update(icon)
        .digest("hex"),
    },
  };
  const items = [
    icon,
    read("src/port-side.svg"),
    read("experiments/gpui-pods/assets/Lucide-LICENSE"),
    ...Object.values(
      JSON.parse(read("experiments/gpui-pods/assets/lucide.json")),
    ).map((s) => Buffer.from(s)),
  ];
  const bytes = Buffer.concat(items);
  assert.match(reviewMacArtwork(bytes, payload).body, /Feather/);
  for (const index of [0, 1, 2, 3])
    assert.throws(() =>
      reviewMacArtwork(Buffer.concat(items.toSpliced(index, 1)), payload),
    );
  assert.throws(() => reviewMacArtwork(bytes, { hashes: {} }));
});

test("DMG advisory review retains medium findings and blocks unknown, high and critical findings", () => {
  const id = component.purl;
  const run = (patch) =>
    checkDmgAdvisories(new Set([id]), [
      {
        file: "app",
        matches: [{ id, finding: "test", severity: "Medium", ...patch }],
      },
    ]);
  run({});
  for (const severity of ["High", "Critical", "Unknown", null])
    assert.throws(() => run({ severity }));
  assert.throws(() => run({ id: "unrecognized" }));
  assert.throws(() => run({ finding: "" }));
});

test("the DMG runtime graph requires matching features for local and registry libraries", () => {
  const graph =
    "gpui-pods v0.1.0 (/private/a b) features=live\nobjc2-core-text v0.3.2 features=a,z (*)";
  const units = [{ id: component.purl, kind: "lib", features: ["z", "a"] }];
  const local = [
    { id: "pkg:cargo/gpui-pods@0.1.0", kind: "bin", features: ["live"] },
  ];
  const report = macRuntimeEvidence(graph, units, local);
  assert.deepEqual(report.entries, [
    "gpui-pods@0.1.0 live",
    "objc2-core-text@0.3.2 a,z",
  ]);
  assert.match(report.sha256, /^[a-f0-9]{64}$/);
  assert.throws(() => macRuntimeEvidence(graph, units, []));
  assert.throws(() => macRuntimeEvidence(graph, [], local));
  assert.throws(() =>
    macRuntimeEvidence(graph.replace("a,z", "z"), units, local),
  );
  assert.throws(() =>
    macRuntimeEvidence(graph, [{ ...units[0], kind: "custom-build" }], local),
  );
});
