import { verifyNativeRuns } from "./native-replay.mjs";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const [file = "tests/measurements.jsonl", mode, target, ...extra] =
  process.argv.slice(2);
const strict = mode === "--matrix";
const platforms = strict ? ["macOS", "Chrome"] : ["macOS", "Windows", "Chrome"];
assert.ok(mode === undefined || strict, "Use FILE --matrix [macOS|Chrome]");
assert.ok(
  target === undefined || platforms.includes(target),
  "Unknown platform",
);
assert.equal(extra.length, 0);
const runs = readFileSync(file === "-" ? 0 : file, "utf8")
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line));

// The original comparison also includes older trials without a visible
// update. Use the stricter check on a fresh GPUI-only capture.
if (strict) {
  for (const trial of runs) {
    assert.equal(trial.ui, "gpui");
    assert.ok(platforms.includes(trial.platform));
    if (target) assert.equal(trial.platform, target);
    assert.ok([1000, 10000, 50000, 100000].includes(trial.n));
    assert.equal(trial.error, undefined);
    assert.equal(trial.visibleChange, true);
    assert.equal(trial.offset, 180);
    assert.ok(!trial.churn);
    assert.ok(
      Number.isInteger(trial.maxBacklog) &&
        trial.maxBacklog >= 0 &&
        trial.maxBacklog < trial.updates,
    );
    for (const key of [
      "firstMs",
      "searchMs",
      "clearMs",
      "scrollMs",
      "streamMs",
      "peakMiB",
    ]) {
      assert.ok(Number.isFinite(trial[key]) && trial[key] > 0, key);
    }
  }
}

if (!strict) verifyNativeRuns(runs);
for (const platform of target ? [target] : platforms) {
  const relevant = runs.filter(
    (r) =>
      r.platform === platform && r.ui === "gpui" && !r.churn && r.visibleChange,
  );
  for (const result of relevant) {
    assert.equal(result.updates, 120);
    assert.ok(
      Number.isInteger(result.rendered) &&
        result.rendered > 0 &&
        result.rendered < 50,
    );
  }
  if (strict) {
    for (const n of [1000, 50000, 100000]) {
      assert.ok(
        relevant.some((r) => r.n === n),
        "Missing " + n + " trial for " + platform,
      );
    }
  }
  const cases = relevant.filter((r) => r.n === 10000);
  assert.ok(cases.length >= 3, "Missing 10k trials for " + platform);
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
