import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { directDmgScope, checkDmgHoldEvidence } from "./gpui-macos-hold.mjs";
const scope = directDmgScope();
const ids = [...scope.libraries, ...scope.additionalLibraries];
const all = [...ids, ...scope.identifiers];
const pkg = (id) => {
  const [name, version] = id.slice(10).split("@");
  return { name, version };
};
function fixture() {
  return {
    evidence: {
      lock: new Map(all.map((id) => [id, true])),
      active: new Map(ids.map((id) => [id, true])),
      runtime: new Set(ids),
      observed: [...all],
      units: ids.map((id) => ({ id })),
    },
    verified: [...ids],
    embedded: all.map(pkg),
  };
}
const check = ({ evidence, verified, embedded }) =>
  checkDmgHoldEvidence(evidence, verified, embedded);
test("direct DMG reconciles all ten holds and requires the exact reviewed files", () => {
  assert.equal(scope.libraries.length, 8);
  assert.equal(scope.additionalLibraries.length, 3);
  assert.deepEqual(scope.identifiers, [
    "pkg:cargo/block2@0.5.1",
    "pkg:cargo/objc2-quartz-core@0.2.2",
  ]);
  for (const id of scope.identifiers) {
    const f = fixture();
    f.evidence.active.set(id, true);
    assert.throws(() => check(f), /Unapproved Apple/);
  }
  assert.deepEqual(scope.absent, [
    "pkg:cargo/objc2-exception-helper@0.1.1",
    "pkg:cargo/objc2-web-kit@0.3.2",
  ]);
  assert.deepEqual(check(fixture()), scope);
  for (const changed of [
    "policy/apple-hold.json",
    "policy/gpui-intake/macos-dmg.json",
    "experiments/gpui-pods/Cargo.lock",
  ])
    assert.throws(
      () =>
        directDmgScope(
          (file) =>
            readFileSync(file, "utf8") + (file === changed ? "changed" : ""),
        ),
      /Recheck Apple/,
    );
});
test("neither legacy package, replacements nor aliases can enter any source of DMG evidence", () => {
  for (const id of [
    ...scope.absent,
    "pkg:cargo/objc2_web_kit@1.2.3",
    "pkg:cargo/objc2@9.0.0",
  ]) {
    for (const add of [
      (f) => f.evidence.lock.set(id, true),
      (f) => f.evidence.active.set(id, true),
      (f) => f.evidence.runtime.add(id),
      (f) => f.evidence.units.push({ id, kind: "custom-build" }),
      (f) => f.evidence.observed.push(id),
      (f) => f.embedded.push({ ...pkg(id), kind: "build" }),
      (f) => f.verified.push(id),
    ]) {
      const f = fixture();
      add(f);
      assert.throws(() => check(f), /Unapproved Apple/);
    }
  }
});
test("a missing reviewed occurrence fails even with a complete lock", () => {
  for (const drop of [
    (f) => f.evidence.active.clear(),
    (f) => f.evidence.runtime.delete(ids[0]),
    (f) => f.evidence.units.pop(),
    (f) => f.evidence.observed.pop(),
    (f) => f.embedded.pop(),
    (f) => f.verified.pop(),
  ]) {
    const f = fixture();
    drop(f);
    assert.throws(() => check(f), /Missing required/);
  }
});
