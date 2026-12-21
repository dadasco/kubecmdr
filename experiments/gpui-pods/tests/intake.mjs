// Compare the active GPUI graphs with the existing intake records.
// This diagnostic cannot approve packages or supply release evidence.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { resolve } from "node:path";
import { parse } from "smol-toml";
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

export function reviewGraph(packages, graph, approvals) {
  const active = activePackages(packages, graph);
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
    else if (!approvals[id]) result.missing.push(id);
    else if (approvals[id].integrity !== active.get(id))
      result.mismatch.push(id);
  }
  return result;
}

export const cwd = new URL("../", import.meta.url);
const policy = (path) =>
  JSON.parse(readFileSync(new URL("../../policy/" + path, cwd)));

// This overlay is local to the preview diagnostics. Never expand a main
// record, an inventory-only scope or a distribution hold through it.
export function intakeApprovals(
  base = policy("dependencies.json"),
  preview = policy("gpui-intake/dependencies.json"),
) {
  const approvals = { ...base.approvals };
  for (const [id, entry] of Object.entries(preview.approvals)) {
    const { license, selected, integrity } = entry;
    const choices = license.split(" OR ");
    if (
      !id.startsWith("pkg:cargo/") ||
      Object.hasOwn(approvals, id) ||
      scopes.has(id) ||
      macosDistributionHolds.includes(id) ||
      !base.allowed.includes(license) ||
      !preview.allowed.includes(license) ||
      !/^[0-9a-f]{64}$/.test(integrity) ||
      Object.keys(entry).length !== 3 ||
      !choices.includes(selected) ||
      selected !== (choices.includes("MIT") ? "MIT" : license) ||
      ![
        "MIT",
        "Apache-2.0",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "Unicode-3.0",
        "Zlib",
      ].includes(selected)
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
      "{p}",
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
    const { registryPackages, ...issues } = report;
    const counts = Object.entries(issues).map(
      ([name, list]) => name + "=" + list.length,
    );
    console.error(target, registryPackages, "registry packages", ...counts);
    if (Object.values(issues).some((list) => list.length)) process.exitCode = 1;
  }
  console.log(JSON.stringify(reports, null, 2));
}
