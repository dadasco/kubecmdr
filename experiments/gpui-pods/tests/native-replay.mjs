import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";

export function verifyReplay(row) {
  assert.equal(row.error, undefined);
  assert.equal(row.n, 10000);
  assert.ok(
    Number.isInteger(row.rendered) && row.rendered > 0 && row.rendered < 50,
  );
  for (const key of ["firstMs", "searchMs", "clearMs", "scrollMs", "streamMs"])
    assert.ok(Number.isFinite(row[key]) && row[key] > 0, key);
  assert.equal(row.offset, 180);
  assert.equal(row.updates, 120);
  assert.equal(row.visibleChange, true);
}

export function verifyNativeRuns(runs) {
  for (const platform of ["macOS", "Windows"]) {
    const trials = runs.filter(
      (r) =>
        r.platform === platform &&
        r.ui === "gpui" &&
        r.n === 10000 &&
        !r.churn &&
        r.visibleChange,
    );
    assert.ok(trials.length >= 3, "Missing 10k native replays for " + platform);
    trials.forEach(verifyReplay);
  }
}

if (import.meta.main) {
  const platform = { darwin: "macOS", win32: "Windows" }[process.platform];
  assert.ok(platform, "Run this check on Windows or macOS");
  const binary = resolve(
    process.env.CARGO_TARGET_DIR || "target",
    "release",
    process.platform === "win32" ? "gpui-pods.exe" : "gpui-pods",
  );
  for (let i = 0; i < 3; i++) {
    // The real GPUI window drives the replay on successive frames. A successful
    // process exit without the final visible-row assertion is not evidence.
    const output = execFileSync(binary, ["--bench", "--count=10000"], {
      encoding: "utf8",
      timeout: 90000,
      killSignal: "SIGKILL",
    });
    const results = output
      .split(/\r?\n/)
      .filter((line) => line.startsWith("DONE "));
    assert.equal(results.length, 1, "Expected a completed native replay");
    const trial = JSON.parse(results[0].slice(5));
    verifyReplay(trial);
    console.log(JSON.stringify({ ...trial, platform, ui: "gpui" }));
  }
}
