// Windows x64 only. Keep the general policy and the two desktop reviews independent.
import { createHash } from "node:crypto";
import { readFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { parse } from "smol-toml";
import {
  activePackages,
  intakeApprovals,
  registryId,
  reviewGraph,
} from "../experiments/gpui-pods/tests/intake.mjs";
import {
  compiledNotices,
  noticeInputs,
} from "../experiments/gpui-pods/tests/notices.mjs";
import {
  matchUnits,
  checkOccurrences,
  windowsGraphs,
  verifyWindowsInventoryRestrictions,
} from "./restrictions.mjs";
import { verifiedLockInventory } from "./gpui-macos-inventory.mjs";

import { execFileSync } from "node:child_process";
import { matchGpuiUnits } from "./gpui-ci.mjs";
import { verifyCompiler } from "./compiler.mjs";
import { windowsPackages } from "./check-windows-binary.mjs";
import { desktopProduct, reconcile } from "./supply.mjs";

const target = "x86_64-pc-windows-msvc";
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const policy = (name) =>
  JSON.parse(
    readFileSync(
      new URL("../policy/gpui-intake/" + name + ".json", import.meta.url),
    ),
  );
const scope = policy("windows");
const intake = policy("dependencies").approvals;
const idOf = ({ name, version }) =>
  "pkg:cargo/" + name + "@" + encodeURIComponent(version);

export function checkWindowsTerms(compiled, active, runtime) {
  const remaining = new Set(Object.keys(scope.approvals)),
    seen = new Set();
  for (const { id, integrity, license, body } of compiled) {
    if (
      seen.has(id) ||
      !active.has(id) ||
      active.get(id) !== integrity ||
      !body?.trim()
    )
      throw Error("Invalid compiled Windows notice " + id);
    seen.add(id);
    // Shared approvals were checked by compiledNotices and the root inventory.
    if (!intake[id]) continue;
    const { role, noticeBlockSHA256, ...record } = scope.approvals[id] ?? {};
    if (
      !remaining.delete(id) ||
      !isDeepStrictEqual(record, intake[id]) ||
      (record.scope && record.scope !== "gpui-library") ||
      record.integrity !== integrity ||
      record.license !== license ||
      !scope.allowed.includes(license) ||
      role !== (runtime.has(id) ? "runtime" : "build") ||
      sha(body) !== noticeBlockSHA256
    )
      throw Error("Unreviewed Windows scope or credit " + id);
  }
  if (remaining.size || seen.size !== active.size)
    throw Error("Incomplete Windows approvals or notices");
}

export function windowsPreflight() {
  // Cargo resolves build dependencies for its host even with --target.
  if (process.platform !== "win32" || process.arch !== "x64")
    throw Error("Windows preflight requires native x64 MSVC");

  const source = readFileSync("experiments/gpui-pods/Cargo.lock", "utf8");
  if (
    scope.channel !== "windows-portable-nsis" ||
    scope.target !== target ||
    sha(source.replaceAll("\r\n", "\n")) !== scope.lockSHA256
  )
    throw Error("Changed Windows scope or GPUI lock");
  const packages = parse(source).package;
  const dir = mkdtempSync(join(tmpdir(), "windows-graphs-"));
  const { full, units } = windowsGraphs(dir);
  const review = reviewGraph(packages, full, intakeApprovals());
  for (const key of ["missing", "restricted", "held", "mismatch"])
    if (review[key].length)
      throw Error("Windows " + key + ": " + review[key].join(", "));
  const active = activePackages(packages, full);
  const runtime = new Set(
    units.map((u) => "pkg:cargo/" + u.split(" ")[0].replace(/\+/g, "%2B")),
  );
  const { compiled } = compiledNotices(noticeInputs(packages), active);
  checkWindowsTerms(compiled, active, runtime);
  const lock = new Map(
    packages.filter((p) => p.source).map((p) => [registryId(p), p.checksum]),
  );
  const local = new Set(packages.filter((p) => !p.source).map(idOf));
  for (const [id, pin] of Object.entries(scope.identifiers)) {
    if (
      active.has(id) ||
      runtime.has(id) ||
      !lock.has(id) ||
      lock.get(id) !== pin.integrity ||
      !["build", "normal"].includes(pin.label) ||
      Object.keys(pin).length !== 2
    )
      throw Error("Invalid Windows identifier-only scope " + id);
  }
  const { all, graphs } = verifiedLockInventory(
    verifyWindowsInventoryRestrictions,
  );
  return { active, runtime, compiled, local, all, graphs, full, units, dir };
}

// Cargo metadata includes optional dependencies even when no unit is built.
// This ordinary build dependency is also reachable through a metadata-only
// normal edge. Do not convert that edge into a runtime approval.
const buildLabel = "pkg:cargo/unicode-ident@1.0.27";

export function checkWindowsMetadata(
  { active, runtime, local },
  units,
  packages,
) {
  const compiled = new Set(units.map(idOf));
  const pending = new Set([
    ...active.keys(),
    ...local,
    ...Object.keys(scope.identifiers),
  ]);
  const observed = new Set();
  if (!active.has(buildLabel) || runtime.has(buildLabel))
    throw Error("Changed unicode-ident build scope");
  for (const entry of packages) {
    const id = idOf(entry),
      pin = scope.identifiers[id];
    const normal = pin
      ? pin.label === "normal"
      : runtime.has(id) || id === buildLabel;
    if (
      !pending.delete(id) ||
      entry.source !== (local.has(id) ? "local" : "crates.io") ||
      (entry.root === true) !== (entry.name === "gpui-pods") ||
      entry.kind !== (normal ? undefined : "build") ||
      (pin
        ? active.has(id) || runtime.has(id) || compiled.has(id)
        : !compiled.has(id))
    )
      throw Error("Unexpected Windows embedded dependency or role " + id);
    if (normal) observed.add(id);
  }
  if (pending.size) throw Error("Missing Windows metadata " + [...pending][0]);
  return observed;
}

export function checkWindowsScan(components, observed) {
  checkOccurrences(components, target);
  const pending = new Set(observed);
  for (const c of components) {
    if (c.type === "file" || desktopProduct(c)) continue;
    const locations = (c.properties ?? []).filter((p) =>
      /^syft:location:\d+:path$/.test(p.name),
    );
    const catalogers = (c.properties ?? []).filter(
      (p) => p.name === "syft:package:foundBy",
    );
    if (
      c.type !== "library" ||
      !pending.delete(c.purl) ||
      idOf(c) !== c.purl ||
      locations.length !== 1 ||
      locations[0].value.replaceAll("\\", "/") !== "/portable/kubecmdr.exe" ||
      catalogers.length !== 1 ||
      catalogers[0].value !== "cargo-auditable-binary-cataloger"
    )
      throw Error("Unexpected Windows artifact component " + c.name);
  }
  if (pending.size)
    throw Error("Incomplete Windows Syft inventory " + [...pending][0]);
}

export function windowsEvidence(preflight, build, bytes, components) {
  const { full, units, all, dir } = preflight;
  verifyCompiler(build, "windows-gpui", sha(bytes));
  matchUnits(units, build);
  const { packages } = JSON.parse(
    execFileSync(
      "cargo",
      [
        "metadata",
        "--manifest-path",
        resolve("experiments/gpui-pods/Cargo.toml"),
        "--offline",
        "--locked",
        "--all-features",
        "--format-version=1",
        "--filter-platform",
        target,
      ],
      { cwd: dir, maxBuffer: 64 * 1024 * 1024 },
    ),
  );
  const scripts = new Set(
    packages
      .filter((p) => p.targets.some((t) => t.kind.includes("custom-build")))
      .map((p) => p.name + " v" + p.version),
  );
  matchGpuiUnits(full, build.units, scripts);
  const observed = checkWindowsMetadata(
    preflight,
    build.units,
    windowsPackages(bytes),
  );
  checkWindowsScan(components, observed);
  for (const row of reconcile(components, all, "desktop", "win32"))
    if (!all.includes(row))
      throw Error("Unverified Windows component " + row.id);
}
