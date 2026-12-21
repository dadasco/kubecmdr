import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { parse } from "smol-toml";
import { registryId } from "../experiments/gpui-pods/tests/intake.mjs";
import { findings } from "./supply.mjs";
import { checkDmgApple } from "./gpui-macos-distribution.mjs";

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
    "f7e01e760cd41a6933be90abb026b50b3e04659757ac0d16e0f67377a042f639",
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
