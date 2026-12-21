import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { parse } from "smol-toml";
import { registryId } from "../experiments/gpui-pods/tests/intake.mjs";
import { findings } from "./supply.mjs";
import {
  checkDmgGraph,
  checkDmgEmbedded,
  checkDmgRecord,
  checkDmgApple,
  checkDmgIdentifiers,
} from "./gpui-macos-distribution.mjs";

const read = (name) =>
  JSON.parse(readFileSync("policy/gpui-intake/" + name + ".json"));
const policy = read("macos-dmg");
const internal = read("macos-development").approvals;
const lock = new Map(
  parse(readFileSync("experiments/gpui-pods/Cargo.lock", "utf8")).package.map(
    (p) => [registryId(p), p.checksum],
  ),
);
const apple = Object.keys(internal);
const evidence = {
  target: "aarch64-apple-darwin",
  channel: "direct-dmg",
  lock,
  runtime: new Set(apple),
  observed: apple,
  activeControls: apple,
  digests: new Map(apple.map((id) => [id, internal[id].noticeSHA256])),
  units: apple.flatMap((id) =>
    internal[id].units.map((kind) => ({
      id,
      kind,
      features: internal[id].features,
    })),
  ),
};
test("direct DMG decisions pin the approved records without changing general release policy", () => {
  assert.equal(
    createHash("sha256").update(JSON.stringify(policy)).digest("hex"),
    "ce7e7f6eb236e262565e883377520d772911298fdcefe7ecd625ce0d4d4ece2a",
  );
  assert.equal(apple.length, 23);
  assert.equal(checkDmgApple(evidence).length, 23);
  for (const [id, p] of Object.entries(policy.approvals)) {
    assert.equal(p.integrity, lock.get(id));
    if (internal[id])
      assert.deepEqual(p, { ...internal[id], scope: "dmg-apple-library" });
    assert.ok(
      findings(
        [{ id, ...p, notice: "text", attribution: "credit" }],
        [],
        policy,
        policy.reviewedOn,
        [policy.target],
      ).some((e) => e.startsWith(id + " ")),
    );
  }
});
test("DMG scope rejects a different channel, target, archive, credit, feature, or incomplete payload", () => {
  const id = apple[0];
  for (const mutate of [
    (e) => (e.channel = "app-store"),
    (e) => (e.target = "x86_64-apple-darwin"),
    (e) => e.lock.set(id, "0".repeat(64)),
    (e) => e.runtime.delete(id),
    (e) => e.digests.delete(id),
    (e) => e.units.pop(),
    (e) => e.units[0].features.push("changed"),
    (e) => (e.observed = []),
    (e) => (e.activeControls = [...apple, "pkg:cargo/extra@1"]),
  ]) {
    const copy = structuredClone(evidence);
    mutate(copy);
    assert.throws(() => checkDmgApple(copy));
  }
});

test("DMG identifier decisions permit no compiled or graph occurrence", () => {
  const metadataOnly = Object.keys(policy.approvals).filter(
    (id) => policy.approvals[id].scope === "dmg-identifier-only",
  );
  assert.equal(metadataOnly.length, 56);
  const input = {
    ...evidence,
    active: new Map(),
    metadataOnly,
    observed: [...apple, ...metadataOnly],
  };
  assert.equal(checkDmgIdentifiers(input).length, 56);
  for (const id of metadataOnly) {
    assert.equal(policy.approvals[id].selected, undefined);
    assert.throws(() =>
      checkDmgIdentifiers({
        ...input,
        units: [...input.units, { id, kind: "custom-build" }],
      }),
    );
    assert.throws(() =>
      checkDmgIdentifiers({ ...input, active: new Map([[id, lock.get(id)]]) }),
    );
    assert.throws(() =>
      checkDmgIdentifiers({ ...input, runtime: new Set([id]) }),
    );
  }
  assert.throws(() => checkDmgIdentifiers({ ...input, observed: apple }));
  assert.throws(() =>
    checkDmgIdentifiers({
      ...input,
      metadataOnly: [...metadataOnly, "unknown"],
    }),
  );
});

test("GPUI direct DMG approvals pin exact compiled roles, notices and intake terms", () => {
  const preview = read("dependencies").approvals;
  const rows = Object.entries(policy.approvals).filter(([, p]) =>
    ["dmg-runtime", "dmg-build"].includes(p.scope),
  );
  assert.equal(rows.length, 125);
  assert.equal(rows.filter(([, p]) => p.scope === "dmg-build").length, 21);
  for (const [id, p] of rows) {
    const { compilerUnits, noticeBlockSHA256, scope, ...record } = p;
    const { scope: intakeScope, ...original } = preview[id];
    assert.deepEqual(record, original);
    assert.ok(!intakeScope || intakeScope === "gpui-library");
    assert.match(noticeBlockSHA256, /^[a-f0-9]{64}$/);
    assert.ok(compilerUnits.length);
  }
});
test("DMG checks reject a changed unit, unreviewed feature, wrong role or missing credit", () => {
  const body = "verified notice";
  const pin = {
    ...policy.approvals["pkg:cargo/gpui@0.3.0"],
    noticeBlockSHA256: createHash("sha256").update(body).digest("hex"),
  };
  const row = { ...pin, body };
  const units = pin.compilerUnits;
  checkDmgRecord(pin, row, units, true);
  for (const bad of [
    units.slice(1),
    [...units, units[0]],
    [{ ...units[0], features: ["wrong"] }, ...units.slice(1)],
  ]) {
    assert.throws(() => checkDmgRecord(pin, row, bad, true));
  }
  assert.throws(() =>
    checkDmgRecord(pin, { ...row, body: "different" }, units, true),
  );
  assert.throws(() => checkDmgRecord(pin, row, units, false));
  assert.throws(() =>
    checkDmgRecord(pin, { ...row, integrity: "0".repeat(64) }, units, true),
  );
});

test("embedded build identifiers require exact tags and absence from all graphs", () => {
  const ids = Object.keys(policy.approvals).filter(
    (id) => policy.approvals[id].scope === "dmg-build-identifier-only",
  );
  assert.equal(ids.length, 17);
  const packages = ids.map((id) => {
    const [name, version] = id.slice(10).split("@").map(decodeURIComponent);
    return { name, version, source: "crates.io", kind: "build" };
  });
  const input = { ...evidence, observed: [], units: [], active: new Map() };
  const verify = (args = {}, pkgs = packages) =>
    checkDmgEmbedded({ ...input, ...args }, pkgs, new Set());
  assert.deepEqual(verify(), ids);
  assert.throws(() => verify({}, packages.slice(1)));
  assert.throws(() => verify({}, packages.concat(packages[0])));
  for (const [i, id] of ids.entries()) {
    assert.throws(() =>
      verify({}, packages.with(i, { ...packages[i], kind: undefined })),
    );
    assert.throws(() => verify({ active: new Map([[id, lock.get(id)]]) }));
    assert.throws(() => verify({ runtime: new Set([id]) }));
    assert.throws(() => verify({ units: [{ id }] }));
  }
});

import { deflateSync } from "node:zlib";
import { embeddedPackages } from "./gpui-macos-embedded.mjs";
test("arm64 review reads only a bounded Cargo metadata section", () => {
  const packages = [{ name: "fixture" }];
  const data = deflateSync(JSON.stringify({ packages }));
  const bytes = Buffer.alloc(184 + data.length);
  for (const [at, value] of [
    [0, 0xfeedfacf],
    [4, 0x100000c],
    [16, 1],
    [20, 152],
    [32, 25],
    [36, 152],
    [96, 1],
    [144, data.length],
    [152, 184],
  ])
    bytes.writeUInt32LE(value, at);
  bytes.write(".dep-v0", 104);
  bytes.write("__DATA", 120);
  data.copy(bytes, 184);
  assert.deepEqual(embeddedPackages(bytes), packages);
  assert.throws(() => embeddedPackages(bytes.subarray(0, -1)));
  for (const pos of [0, 4, 16, 20, 32, 36, 96, 104, 120, 144, 152, 184]) {
    const bad = Buffer.from(bytes);
    bad[pos] ^= 1;
    assert.throws(() => embeddedPackages(bad));
  }
});

test("the approved direct DMG runtime digest is separate from the desktop graph", () => {
  assert.equal(
    policy.runtimeGraphSHA256,
    "2684e124a638fef37c871509250f4a41f53768e9c819c09438e0369039da206a",
  );
  assert.notEqual(
    policy.runtimeGraphSHA256,
    read("../runtime-graphs")[policy.target],
  );
  assert.throws(() => checkDmgGraph(evidence, ["gpui-pods@0.1.0 live"]));
});
