import assert from "node:assert/strict";
import test from "node:test";
import { verifyReplay, verifyNativeRuns } from "./native-replay.mjs";

const trial = {
  n: 10000,
  firstMs: 120,
  rendered: 26,
  searchMs: 25,
  clearMs: 20,
  scrollMs: 1000,
  offset: 180,
  updates: 120,
  streamMs: 11999,
  visibleChange: true,
};

test("a complete replay includes search, clear, scroll and a rendered final change", () => {
  verifyReplay(trial);
  for (const invalid of [
    { n: 1000 },
    { rendered: 10000 },
    { updates: 119 },
    { offset: 0 },
    { visibleChange: false },
    { searchMs: 0 },
    { clearMs: undefined },
    { scrollMs: NaN },
    { error: "timeout" },
  ])
    assert.throws(() => verifyReplay({ ...trial, ...invalid }));
});

test("browser or one native system alone cannot establish desktop parity", () => {
  const runs = ["macOS", "Windows", "Chrome"].flatMap((platform) =>
    Array.from({ length: 3 }, () => ({ ...trial, platform, ui: "gpui" })),
  );
  verifyNativeRuns(runs);
  for (const platform of ["Windows", "macOS"]) {
    assert.throws(() =>
      verifyNativeRuns(runs.filter((r) => r.platform !== platform)),
    );
    const copy = structuredClone(runs);
    copy.find((r) => r.platform === platform).visibleChange = false;
    assert.throws(() => verifyNativeRuns(copy));
  }
});
