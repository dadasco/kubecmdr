import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { join, resolve } from "node:path";
import assert from "node:assert/strict";
const out = resolve(process.env.CARGO_TARGET_DIR ?? "target");
const args = [
  "build",
  "--locked",
  "--example",
  "inventory_memory",
  "--release",
  "--target-dir",
  out,
];
const target = "wasm32-unknown-unknown";
execFileSync("cargo", args, { stdio: "inherit" });
execFileSync("cargo", [...args, "--target", target], { stdio: "inherit" });
const native = join(
  out,
  "release",
  "examples",
  process.platform === "win32" ? "inventory_memory.exe" : "inventory_memory",
);
const wasm = join(out, target, "release", "examples", "inventory_memory.wasm");
const bindings = join(out, "inventory-memory");
execFileSync("wasm-bindgen", [wasm, "--target", "web", "--out-dir", bindings], {
  stdio: "inherit",
});
const api = await import(pathToFileURL(join(bindings, "inventory_memory.js")));
api.initSync({
  module: readFileSync(join(bindings, "inventory_memory_bg.wasm")),
});
const summary = [];
const initial = new Map();
function record(
  platform,
  count,
  [input, peak, retained, small, paged, members, secondary, selectors],
) {
  assert(peak >= input && peak >= retained && small > 0 && retained > 0);
  assert(
    paged >= retained && paged < peak,
    "Paged projection should reduce peak requests",
  );
  assert(secondary > 0 && secondary < retained && members > 0);
  assert(selectors > secondary && selectors < retained);
  if (count === 1000) initial.set(platform, retained);
  assert(
    small <= initial.get(platform) * 1.1,
    platform + " did not release its previous list",
  );
  const mib = (n) => Number((n / 1048576).toFixed(2));
  summary.push({
    platform,
    count,
    input: mib(input),
    fullPeak: mib(peak),
    modeledPagedPeak: mib(paged),
    retained: mib(retained),
    bytesPerPod: Math.round(retained / count),
    relistTo1k: mib(small),
    members,
    secondary: mib(secondary),
    selectors: mib(selectors),
  });
}
const requested =
  process.argv.length > 2 ? process.argv.slice(2).map(Number) : [10000];
for (const count of new Set([1000, ...requested])) {
  assert(
    [1000, 10000, 50000, 100000].includes(count),
    "Use 1000, 10000, 50000 or 100000",
  );
  const [actual, ...values] = execFileSync(native, [String(count)], {
    encoding: "utf8",
  })
    .trim()
    .split(" ")
    .map(Number);
  assert.equal(actual, count);
  record("native", count, values);
  assert.equal(api.measure(count), count);
  record(
    "wasm",
    count,
    [0, 1, 2, 3, 4, 5, 6, 7].map((i) => api.result(i)),
  );
}
console.log(
  "Outstanding Rust allocation requests in MiB. Peaks include input and projection. Paged peak models a single decoded page at a time including its construction. This excludes the host's encoded snapshot and browser transport buffers. Reallocation counts both buffers.",
);
console.table(summary);
