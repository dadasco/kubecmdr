import test from "node:test";
import assert from "node:assert/strict";
import { checkInventoryScopes } from "./gpui-macos-inventory.mjs";
const row = {
  id: "pkg:cargo/fixture@0.1.0",
  license: "MIT",
  integrity: "1".repeat(64),
};
const entry = { ...row, attribution: "author", notice: "license text" };
const common = { ...row, id: "pkg:cargo/other@0.1.0" };
test("Mac lock checks keep shared records in the application policy and verify every vendored occurrence", () => {
  const copy = { ...row, vendored: { path: "asset" } };
  const check = (rows, records = [entry], shared = new Set([common.id])) =>
    checkInventoryScopes(rows, records, shared);
  assert.deepEqual(check([common, row, copy]), [common]);
  for (const rows of [
    [copy],
    [row, row],
    [row, { ...copy, coverage: "changed" }],
    [{ ...row, license: "other" }],
    [{ ...row, integrity: "0".repeat(64) }],
  ])
    assert.throws(() => check(rows));
  assert.throws(() => check([row], [entry], new Set([row.id])));
  for (const records of [
    [entry, entry],
    [{ ...entry, notice: "" }],
    [{ ...entry, attribution: "" }],
    [{ ...entry, coverage: "unverified" }],
  ])
    assert.throws(() => check([row], records));
});
