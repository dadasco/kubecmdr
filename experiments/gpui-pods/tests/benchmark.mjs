import { verifyNativeRuns } from "./native-replay.mjs";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const runs = readFileSync(process.argv[2] || "tests/measurements.jsonl", "utf8")
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line));
verifyNativeRuns(runs);
for (const platform of ["macOS", "Windows", "Chrome"]) {
  const cases = runs.filter(
    (r) =>
      r.platform === platform &&
      r.ui === "gpui" &&
      r.n === 10000 &&
      !r.churn &&
      r.visibleChange,
  );
  assert.ok(cases.length >= 3, "Missing 10k trials for " + platform);
  for (const result of cases) {
    assert.equal(result.updates, 120);
    assert.ok(result.rendered > 0 && result.rendered < 50);
  }
  const median = (k) =>
    cases.map((r) => r[k]).sort((a, b) => a - b)[Math.floor(cases.length / 2)];
  const result = Object.fromEntries(
    ["firstMs", "searchMs", "clearMs", "streamMs"].map((k) => [k, median(k)]),
  );
  console.log(platform, result);
  assert.ok(result.firstMs < 250);
  assert.ok(result.searchMs < 100 && result.clearMs < 100);
  assert.ok(result.streamMs <= 12500);
}
