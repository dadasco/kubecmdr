import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const trials = readFileSync(
  new URL("./measurements-e4cc764-chrome.jsonl", import.meta.url),
  "utf8",
)
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line));
function check(rows, ...platform) {
  const result = spawnSync(
    process.execPath,
    ["tests/benchmark.mjs", "-", "--matrix", ...platform],
    {
      cwd: new URL("../", import.meta.url),
      input: rows.map((r) => JSON.stringify(r)).join("\n"),
      encoding: "utf8",
    },
  );
  assert.ifError(result.error);
  return result.status;
}
test("a single platform requires an explicit selection", () => {
  assert.equal(check(trials, "Chrome"), 0);
  assert.notEqual(check(trials), 0);
  assert.notEqual(check(trials, "macOS"), 0);
});
test("each size and all three 10k trials are required", () => {
  for (const [index] of trials.entries()) {
    assert.notEqual(
      check(
        trials.filter((_, i) => i !== index),
        "Chrome",
      ),
      0,
    );
  }
});
test("a failed, incomplete or unrendered large trial fails the check", () => {
  for (const change of [
    { error: "timeout" },
    { updates: 119 },
    { visibleChange: false },
    { rendered: 100000 },
    { peakMiB: 0 },
    { scrollMs: null },
    { maxBacklog: undefined },
  ]) {
    assert.notEqual(
      check(
        trials.map((r) => (r.n === 100000 ? { ...r, ...change } : r)),
        "Chrome",
      ),
      0,
    );
  }
});
