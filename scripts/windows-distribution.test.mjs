import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { windowsInventoryPins, macInventoryPins } from "./restrictions.mjs";
const read = (p) => readFileSync(new URL("../" + p, import.meta.url));
const policy = JSON.parse(read("policy/gpui-intake/windows.json"));
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
test("Windows graph review changes only the GPUI Windows pin against the five-target inventory", () => {
  const pins = windowsInventoryPins();
  assert.deepEqual(pins, {
    ...macInventoryPins(),
    "x86_64-pc-windows-msvc":
      "ad39076e55177591511e81c8a46671d3c334a30f38ca8eb0ce037769e6ef4201",
  });
  assert.notEqual(pins[policy.target], macInventoryPins()[policy.target]);
  assert.equal(
    policy.fullGraphSHA256,
    "84cf0624472c843783a3847caca4500048050cd3a4a97dd57620cd0e783ab51b",
  );
  assert.equal(
    policy.lockSHA256,
    sha(
      read("experiments/gpui-pods/Cargo.lock")
        .toString()
        .replaceAll("\r\n", "\n"),
    ),
  );
});
test("Windows records preserve the exact selections and the two library exclusions", () => {
  const intake = JSON.parse(
    read("policy/gpui-intake/dependencies.json"),
  ).approvals;
  const rows = Object.entries(policy.approvals);
  assert.equal(rows.length, 113);
  assert.equal(rows.filter(([, a]) => a.role === "runtime").length, 100);
  assert.deepEqual(
    rows.filter(([, a]) => a.scope).map(([id]) => id),
    ["pkg:cargo/gpui@0.3.0", "pkg:cargo/read-fonts@0.41.0"],
  );
  for (const [id, { role, noticeBlockSHA256, ...record }] of rows) {
    assert.deepEqual(record, intake[id]);
    assert.ok(policy.allowed.includes(record.license));
    assert.ok(["runtime", "build"].includes(role));
    assert.match(noticeBlockSHA256, /^[a-f0-9]{64}$/);
    assert.ok(!policy.identifiers[id]);
  }
  const ids = Object.values(policy.identifiers);
  assert.equal(ids.length, 92);
  assert.equal(ids.filter((i) => i.label === "normal").length, 70);
  for (const id of ids)
    assert.deepEqual(Object.keys(id), ["label", "integrity"]);
});

test("Windows notice review fails on missing, reclassified or altered terms", async () => {
  const { checkWindowsTerms } = await import("./windows-distribution.mjs");
  const id = "pkg:cargo/gpui@0.3.0";
  const { license, integrity } = policy.approvals[id];
  const active = new Map([[id, integrity]]);
  const row = { id, integrity, license, body: "changed credit" };
  assert.throws(() => checkWindowsTerms([], active, new Set()), /Incomplete/);
  assert.throws(
    () => checkWindowsTerms([row], active, new Set([id])),
    /credit/,
  );
  assert.throws(() => checkWindowsTerms([row], active, new Set()), /scope/);
  assert.throws(
    () => checkWindowsTerms([row], new Map(), new Set()),
    /Invalid/,
  );
});
