// Compare the active GPUI graphs with the existing intake records.
// This diagnostic cannot approve packages or supply release evidence.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { parse } from "smol-toml";
import {
  macosDistributionHolds,
  scopes,
} from "../../../scripts/restrictions.mjs";

const registry = "registry+https://github.com/rust-lang/crates.io-index";
const targets = [
  "aarch64-apple-darwin",
  "x86_64-pc-windows-msvc",
  "wasm32-unknown-unknown",
];

export function reviewGraph(packages, graph, approvals) {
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
    if (
      !pkg.source &&
      (pkg.name === "gpui-pods" || pkg.name.startsWith("kubecmdr-"))
    )
      continue;
    if (pkg.source !== registry || !/^[0-9a-f]{64}$/.test(pkg.checksum ?? ""))
      throw Error("Unsupported GPUI package " + key);
    const id = "pkg:cargo/" + pkg.name + "@" + encodeURIComponent(pkg.version);
    active.set(id, pkg.checksum);
  }
  if (!active.size) throw Error("Empty GPUI dependency graph");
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

if (import.meta.main) {
  const cwd = new URL("../", import.meta.url);
  const packages = parse(
    readFileSync(new URL("Cargo.lock", cwd), "utf8"),
  ).package;
  const { approvals } = JSON.parse(
    readFileSync(new URL("../../policy/dependencies.json", cwd)),
  );
  const reports = {};
  for (const target of targets) {
    const output = execFileSync(
      "cargo",
      [
        "tree",
        "--locked",
        "--offline",
        "--all-features",
        "--target",
        target,
        "--edges",
        "normal,build",
        "--prefix",
        "none",
        "--format",
        "{p}",
      ],
      { cwd, encoding: "utf8" },
    );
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
