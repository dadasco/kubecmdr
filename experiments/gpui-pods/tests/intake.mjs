// Compare the active GPUI graphs with the existing intake records.
// This diagnostic cannot approve packages or supply release evidence.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { resolve } from "node:path";
import {
  libraryRule,
  inventorySelection,
  isPreviewInventoryOnly,
} from "../../../scripts/compiler.mjs";
import { parse } from "smol-toml";
import {
  reviewedFuzzer,
  reviewedEgl,
  reviewedFloatOrd,
  reviewedSvgFmt,
} from "../../../scripts/supply.mjs";
import {
  macosDistributionHolds,
  scopes,
} from "../../../scripts/restrictions.mjs";

const registry = "registry+https://github.com/rust-lang/crates.io-index";
export const targets = [
  "aarch64-apple-darwin",
  "x86_64-pc-windows-msvc",
  "wasm32-unknown-unknown",
];

const local = new Set([
  "gpui-pods",
  "kubecmdr-cluster",
  "kubecmdr-core",
  "kubecmdr-engine",
  "kubecmdr-google",
  "kubecmdr-local",
  "kubecmdr-model",
]);

export function registryId(pkg) {
  if (!pkg.source && local.has(pkg.name)) return null;
  if (
    pkg.source !== registry ||
    !/^[0-9a-f]{64}$/.test(pkg.checksum ?? "") ||
    !/^[a-zA-Z0-9_-]+$/.test(pkg.name) ||
    !/^[0-9][0-9A-Za-z.+-]*$/.test(pkg.version)
  )
    throw Error("Unsupported GPUI package " + pkg.name);
  return "pkg:cargo/" + pkg.name + "@" + encodeURIComponent(pkg.version);
}

export function activePackages(packages, graph) {
  const locked = new Map();
  for (const pkg of packages) {
    const key = pkg.name + " v" + pkg.version;
    if (locked.has(key)) throw Error("Ambiguous lock entry " + key);
    locked.set(key, pkg);
  }
  const lines = graph.trim().split(/\r?\n/);
  if (!lines[0].startsWith("gpui-pods v")) throw Error("Unexpected graph root");
  const active = new Map();
  for (const line of lines) {
    const key = line.split(" ", 2).join(" ");
    const pkg = locked.get(key);
    if (!pkg) throw Error("Graph entry missing from GPUI lock");
    const id = registryId(pkg);
    if (id) active.set(id, pkg.checksum);
  }
  if (!active.size) throw Error("Empty GPUI dependency graph");
  return active;
}

export {
  isAomInventoryOnly,
  isPreviewInventoryOnly,
} from "../../../scripts/compiler.mjs";

export function reviewGraph(packages, graph, approvals) {
  const active = activePackages(packages, graph);
  // The ANSI module has separate Apache terms. Check every occurrence before
  // relying on the package-level MIT decision, including repeated build units.
  const unreviewedVte = graph
    .split(/\r?\n/)
    .some(
      (line) =>
        /^vte v0\.15\.0(?: |$)/.test(line) &&
        !/^vte v0\.15\.0 features=default,std(?: \(\*\))?$/.test(line),
    );
  const result = {
    registryPackages: active.size,
    missing: [],
    mismatch: [],
    restricted: [],
    held: [],
  };
  for (const id of [...active.keys()].sort()) {
    if (macosDistributionHolds.includes(id)) result.held.push(id);
    else if (scopes.has(id)) result.restricted.push(id);
    else if (sdkHolds[id]) {
      if (sdkHolds[id].integrity !== active.get(id)) result.mismatch.push(id);
      else result.held.push(id);
    } else if (!approvals[id]) result.missing.push(id);
    else if (
      approvals[id].integrity !== active.get(id) ||
      (id === "pkg:cargo/vte@0.15.0" && unreviewedVte)
    )
      result.mismatch.push(id);
    else if (isPreviewInventoryOnly(id)) result.restricted.push(id);
    else if (libraryRule(id)) {
      const prefix = id.slice(10).replace("@", " v");
      const expected = prefix + " features=" + libraryRule(id).features;
      const outside = graph
        .split(/\r?\n/)
        .some(
          (line) =>
            (line === prefix || line.startsWith(prefix + " ")) &&
            line !== expected &&
            line !== expected + " (*)",
        );
      if (outside) result.restricted.push(id);
      else (result.libraryOnly ??= []).push(id);
    }
  }
  return result;
}

export const cwd = new URL("../", import.meta.url);
const policy = (path) =>
  JSON.parse(readFileSync(new URL("../../policy/" + path, cwd)));

export const sdkHolds = policy("gpui-intake/sdk-holds.json").packages;

// Only these exact preview versions may use declarations outside the main
// allowlist. The archive and lock checks bind the decision to its checksum.
const additionalChoices = new Map([
  ["pkg:cargo/imgref@1.12.3", ["CC0-1.0 OR Apache-2.0", "Apache-2.0"]],
  [
    "pkg:cargo/macro_rules_attribute-proc_macro@0.2.3",
    ["Apache-2.0 OR MIT OR Zlib", "MIT"],
  ],
  [
    "pkg:cargo/macro_rules_attribute@0.2.3",
    ["Apache-2.0 OR MIT OR Zlib", "MIT"],
  ],
  ["pkg:cargo/moxcms@0.8.2", ["BSD-3-Clause OR Apache-2.0", "BSD-3-Clause"]],
  ["pkg:cargo/pxfm@0.2.2", ["BSD-3-Clause OR Apache-2.0", "BSD-3-Clause"]],
  ["pkg:cargo/self_cell@1.3.0", ["Apache-2.0 OR GPL-2.0-only", "Apache-2.0"]],
]);

export function intakeChoice(id, license, allowed) {
  const additional = additionalChoices.get(id);
  if (additional) return additional[0] === license ? additional[1] : undefined;
  if (!allowed.includes(license)) return undefined;
  return license.split(" OR ").includes("MIT") ? "MIT" : license;
}

const retainBoth = new Map([
  ["pkg:cargo/console_error_panic_hook@0.1.7", "Apache-2.0/MIT"],
  ["pkg:cargo/qoi@0.4.1", "MIT/Apache-2.0"],
  ["pkg:cargo/quick-error@2.0.1", "MIT/Apache-2.0"],
  ["pkg:cargo/rangemap@1.9.0", "MIT/Apache-2.0"],
]);

const archiveGrants = new Map([
  ["pkg:cargo/bitstream-io@4.10.0", ["MIT/Apache-2.0", "src/lib.rs"]],
  ["pkg:cargo/etagere@0.2.15", ["MIT/Apache-2.0", "README.md"]],
  ["pkg:cargo/flume@0.12.0", ["Apache-2.0/MIT", "README.md"]],
  ["pkg:cargo/mac-notification-sys@0.6.16", ["MIT/Apache-2.0", "README.md"]],
  ["pkg:cargo/num-bigint-dig@0.9.1", ["MIT/Apache-2.0", "src/lib.rs"]],
  ["pkg:cargo/pathfinder_geometry@0.5.1", ["MIT/Apache-2.0", "src/lib.rs"]],
  ["pkg:cargo/rustc-demangle@0.1.28", ["MIT/Apache-2.0", "README.md"]],
  ["pkg:cargo/rustc-hash@1.1.0", ["Apache-2.0/MIT", "src/lib.rs"]],
  ["pkg:cargo/unicode-properties@0.1.3", ["MIT/Apache-2.0", "src/lib.rs"]],
  ["pkg:cargo/unicode-vo@0.1.0", ["MIT/Apache-2.0", "README.md"]],
  ["pkg:cargo/wio@0.2.2", ["MIT/Apache-2.0", "src/lib.rs"]],
]);

function validTerms(id, entry, allowed) {
  const { license, selected, treatment, obligations, noticeSHA256 } = entry;
  const inventory = inventorySelection(id);
  if (id === "pkg:cargo/libfuzzer-sys@0.4.13")
    return inventory === selected && reviewedFuzzer(id, entry);
  if (id === "pkg:cargo/khronos-egl@6.0.0")
    return inventory === selected && reviewedEgl(id, entry);
  if (inventory || entry.scope === "gpui-inventory") {
    return (
      !!inventory &&
      entry.scope === "gpui-inventory" &&
      selected === inventory &&
      Object.keys(entry).length === 4 &&
      allowed.includes(license) &&
      license.split(" OR ").includes(selected)
    );
  }
  const rule = libraryRule(id);
  if (rule || entry.scope === "gpui-library")
    return (
      !!rule &&
      entry.scope === "gpui-library" &&
      entry.integrity === rule.integrity &&
      license === rule.license &&
      selected === rule.selected &&
      Object.keys(entry).length === 4
    );
  if (license === "MIT / Apache-2.0") return reviewedFloatOrd(id, entry);
  if (id === "pkg:cargo/svg_fmt@0.4.5") return reviewedSvgFmt(id, entry);
  if (archiveGrants.has(id)) {
    const [expression, source] = archiveGrants.get(id);
    return (
      allowed.includes(license) &&
      expression === license &&
      selected === "MIT" &&
      entry.choiceSource === source &&
      /^[a-f0-9]{64}$/.test(entry.choiceSHA256) &&
      Object.keys(entry).length === 5
    );
  }
  if (retainBoth.has(id)) {
    return (
      allowed.includes(license) &&
      retainBoth.get(id) === license &&
      Object.keys(entry).length === 5 &&
      treatment === "retain-both" &&
      Array.isArray(obligations) &&
      obligations.length === 2 &&
      obligations[0] === "Apache-2.0" &&
      obligations[1] === "MIT" &&
      Object.keys(noticeSHA256 ?? {}).length === 2 &&
      ["LICENSE-APACHE", "LICENSE-MIT"].every((name) =>
        /^[a-f0-9]{64}$/.test(noticeSHA256[name]),
      )
    );
  }
  return (
    Object.keys(entry).length === 3 &&
    license.split(" OR ").includes(selected) &&
    selected === intakeChoice(id, license, allowed) &&
    ((license === "MPL-2.0" && id === "pkg:cargo/cbindgen@0.28.0") ||
      [
        "MIT",
        "Apache-2.0",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "Unicode-3.0",
        "Zlib",
      ].includes(selected))
  );
}

// This overlay is local to the preview diagnostics. Never expand a main
// record, an inventory-only scope or a distribution hold through it.
export function intakeApprovals(
  base = policy("dependencies.json"),
  preview = policy("gpui-intake/dependencies.json"),
) {
  const approvals = { ...base.approvals };
  for (const id of Object.keys(sdkHolds)) {
    if (Object.hasOwn(approvals, id) || Object.hasOwn(preview.approvals, id))
      throw Error("Invalid GPUI intake record under SDK hold " + id);
  }
  for (const [id, entry] of Object.entries(preview.approvals)) {
    const { license, integrity } = entry;
    if (
      !id.startsWith("pkg:cargo/") ||
      Object.hasOwn(approvals, id) ||
      scopes.has(id) ||
      macosDistributionHolds.includes(id) ||
      !preview.allowed.includes(license) ||
      !/^[0-9a-f]{64}$/.test(integrity) ||
      !validTerms(id, entry, base.allowed)
    )
      throw Error("Invalid GPUI intake record " + id);
    approvals[id] = entry;
  }
  return approvals;
}

// Resolve relative overrides before switching Cargo to the preview directory.
export function cargoOptions(env = process.env) {
  const home = resolve(env.CARGO_HOME || resolve(homedir(), ".cargo"));
  return {
    cwd,
    env: { ...env, CARGO_HOME: home },
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  };
}

export function cargoGraph(target, edges = "normal,build") {
  return execFileSync(
    "cargo",
    [
      "tree",
      "--locked",
      "--offline",
      "--all-features",
      "--target",
      target,
      "--edges",
      edges,
      "--prefix",
      "none",
      "--format",
      "{p} features={f}",
    ],
    cargoOptions(),
  );
}

if (import.meta.main) {
  const packages = parse(
    readFileSync(new URL("Cargo.lock", cwd), "utf8"),
  ).package;
  const approvals = intakeApprovals();
  const reports = {};
  for (const target of targets) {
    const output = cargoGraph(target);
    const report = reviewGraph(packages, output, approvals);
    reports[target] = report;
    const { registryPackages, libraryOnly = [], ...issues } = report;
    const counts = Object.entries(issues).map(
      ([name, list]) => name + "=" + list.length,
    );
    console.error(
      target,
      registryPackages,
      "registry packages",
      ...counts,
      "library-only=" + libraryOnly.length,
    );
    if (Object.values(issues).some((list) => list.length)) process.exitCode = 1;
  }
  console.log(JSON.stringify(reports, null, 2));
}
