// Same Rust code and workload on the native target and in Node's WebAssembly runtime.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { performance } from "node:perf_hooks";
import assert from "node:assert/strict";
const out = resolve(process.env.CARGO_TARGET_DIR ?? "target");
const args = [
  "build",
  "--locked",
  "--example",
  "log_tail",
  "--release",
  "--target-dir",
  out,
];
const wasmTarget = "wasm32-unknown-unknown";
execFileSync("cargo", args, { stdio: "inherit" });
execFileSync("cargo", [...args, "--target", wasmTarget], { stdio: "inherit" });
const native = join(
  out,
  "release",
  "examples",
  process.platform === "win32" ? "log_tail.exe" : "log_tail",
);
const wasm = join(out, wasmTarget, "release", "examples", "log_tail.wasm");
const { instance } = await WebAssembly.instantiate(readFileSync(wasm));
const summary = [];
for (const [which, [name, steps, expected]] of [
  ["ASCII 8 KiB", 512, 13108],
  ["ASCII 256 B", 4096, 13108],
  ["Unicode 8 KiB", 512, 3277],
  ["Short lines", 256, 2000],
  ["Filtered 256 B", 512, 11648],
  ["Dense Find 256 B", 8, 13108],
].entries()) {
  const desktop = [],
    web = [];
  instance.exports.measure(which, 5);
  for (let i = 0; i < 5; i++) {
    const [rows, ms] = execFileSync(native, [String(which), String(steps)], {
      encoding: "utf8",
    })
      .trim()
      .split(" ")
      .map(Number);
    assert.equal(rows, expected);
    desktop.push(ms);
    const t = performance.now();
    const result = instance.exports.measure(which, steps);
    web.push(performance.now() - t);
    assert.equal(result, expected);
  }
  const median = (values) => Number(values.sort((a, b) => a - b)[2].toFixed(3));
  summary.push({ name, steps, nativeMs: median(desktop), wasmMs: median(web) });
}
console.log(
  "Median of five runs in ms, including initial fill and filter setup",
);
console.table(summary);
