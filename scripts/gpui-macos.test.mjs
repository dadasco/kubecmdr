import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { parse } from "smol-toml";
import { findings } from "./supply.mjs";
import {
  checkMacGraph,
  checkMacUnits,
  internalMacReport,
} from "./gpui-macos.mjs";
import {
  intakeApprovals,
  registryId,
  sdkHolds,
} from "../experiments/gpui-pods/tests/intake.mjs";

const json = (name) => JSON.parse(readFileSync("policy/" + name + ".json"));
const policy = json("gpui-intake/macos-development");
const { target, approvals } = policy;
const pins = Object.entries(approvals);
const active = new Map(
  parse(readFileSync("experiments/gpui-pods/Cargo.lock", "utf8")).package.map(
    (p) => [registryId(p), p.checksum],
  ),
);
const graph = [
  "gpui-pods v0.1.0 features=live",
  ...pins.map(
    ([id, p]) =>
      id.slice(10).replace("@", " v") + " features=" + p.features.join(","),
  ),
].join("\n");
const units = pins.flatMap(([id, p]) =>
  p.units.map((kind) => ({ id, kind, features: p.features })),
);

test("internal Apple Silicon records cannot grant distribution or change application scopes", () => {
  const holds = json("apple-hold");
  const base = json("dependencies");
  assert.equal(
    createHash("sha256").update(JSON.stringify(policy)).digest("hex"),
    "838e4c0aabd3657376ecf1640fe97c83a2d4151a9981e33643672c9c418f23d1",
  );
  assert.equal(pins.length, 21);
  for (const [id, p] of pins) {
    const evidence = sdkHolds[id] ?? holds[id] ?? base.approvals[id];
    assert.equal(p.integrity, evidence.integrity);
    assert.equal(p.integrity, active.get(id));
    assert.equal(p.license, evidence.license);
    assert.ok(policy.allowed.includes(p.license));
    assert.ok(p.license.split(" OR ").includes(p.selected));
    assert.equal(p.scope, "gpui-macos-internal");
    const row = { ...p, id, notice: "text", attribution: "credit" };
    assert.ok(
      findings([row], [], policy, policy.reviewedOn, [target]).some((e) =>
        e.startsWith(id + " "),
      ),
    );
    assert.throws(
      () => intakeApprovals(base, { ...policy, approvals: { [id]: p } }),
      /Invalid GPUI intake/,
    );
  }
});

test("internal macOS preflight checks target, checksum and every feature occurrence", () => {
  const first = graph.split("\n")[1];
  checkMacGraph(target, graph + "\n" + first + " (*)", active);
  for (const bad of [
    graph + "\n" + first + ",unexpected",
    graph + "\n" + first.split(" features=")[0],
    graph.replace(first + "\n", ""),
    graph.replace(first, first.replace(/ v[^ ]+/, " v99.0.0")),
  ]) {
    assert.throws(() => checkMacGraph(target, bad, active), /macOS/);
  }
  assert.throws(
    () => checkMacGraph("x86_64-pc-windows-msvc", graph, active),
    /macOS/,
  );
  assert.throws(
    () =>
      checkMacGraph(
        target,
        graph,
        new Map(active).set(pins[0][0], "0".repeat(64)),
      ),
    /macOS/,
  );
});

test("internal review requires the exact libraries and build scripts", () => {
  checkMacUnits(target, units);
  const script = units.find((u) => u.kind === "custom-build");
  assert.ok(script);
  for (const invalid of [
    units.filter((u) => u !== script),
    units.slice(1),
    [...units, script],
    [...units, { ...script, kind: "example" }],
    [{ ...units[0], features: ["wrong"] }, ...units.slice(1)],
  ]) {
    assert.throws(() => checkMacUnits(target, invalid), /macOS/);
  }
  assert.throws(() => checkMacUnits("x86_64-apple-darwin", units), /macOS/);
});

test("internal checks retain all release holds and flag uncovered versions", () => {
  const restricted = pins
    .filter(([id]) => id in json("dependencies").approvals)
    .map(([id]) => id);
  const held = pins.map(([id]) => id).filter((id) => !restricted.includes(id));
  assert.equal(restricted.length, 3);
  const extra = "pkg:cargo/extra@1.2.3";
  const intake = { held: [...held, extra], restricted };
  const original = structuredClone(intake);
  const report = internalMacReport(intake);
  assert.deepEqual(intake, original);
  assert.deepEqual(report.unresolved, [extra]);
  assert.deepEqual(report.verified, Object.keys(approvals));
  assert.throws(
    () => internalMacReport({ held, restricted: [] }),
    /underlying macOS/,
  );
});
