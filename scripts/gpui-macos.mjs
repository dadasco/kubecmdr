// Internal GPUI development on controlled Apple Silicon Macs only.
// Never merge these decisions into application or release approvals.
import { readFileSync } from "node:fs";

const policy = JSON.parse(
  readFileSync(
    new URL("../policy/gpui-intake/macos-development.json", import.meta.url),
  ),
);
const records = Object.entries(policy.approvals);
const names = new Set(records.map(([id]) => id.slice(10).split("@")[0]));

function requireTarget(target) {
  if (
    target !== "aarch64-apple-darwin" ||
    policy.target !== target ||
    !records.length
  )
    throw Error("Internal macOS approval requires Apple Silicon");
}

function reviewed(id) {
  const entry = policy.approvals[id];
  if (!entry && names.has(id.slice(10).split("@")[0]))
    throw Error("Unreviewed macOS version " + id);
  return entry;
}

export function checkMacGraph(target, graph, active) {
  requireTarget(target);
  const pending = new Set(records.map(([id]) => id));
  for (const line of graph.trim().split(/\r?\n/)) {
    const [name, version] = line.split(" ", 2);
    if (!names.has(name)) continue;
    const id = "pkg:cargo/" + name + "@" + version.slice(1);
    const pin = reviewed(id);
    const expected =
      name + " " + version + " features=" + pin.features.join(",");
    if (
      pin.scope !== "gpui-macos-internal" ||
      active.get(id) !== pin.integrity ||
      (line !== expected && line !== expected + " (*)")
    )
      throw Error("Outside internal macOS graph scope " + id);
    pending.delete(id);
  }
  if (pending.size)
    throw Error("Missing macOS dependencies " + [...pending].join(", "));
}

export function checkMacNotices(digests) {
  for (const [id, pin] of records)
    if (
      !digests.has(id) ||
      !/^[a-f0-9]{64}$/.test(pin.noticeSHA256) ||
      digests.get(id) !== pin.noticeSHA256
    )
      throw Error("Unverified internal macOS notice " + id);
}

export function checkMacUnits(target, units) {
  requireTarget(target);
  const pending = new Map(records.map(([id, p]) => [id, new Set(p.units)]));
  for (const { id, kind, features } of units) {
    const pin = reviewed(id);
    if (!pin) continue;
    if (
      !pending.get(id).delete(kind) ||
      JSON.stringify(features) !== JSON.stringify(pin.features)
    )
      throw Error("Outside internal macOS compiler scope " + id);
  }
  for (const [id, kinds] of pending)
    if (kinds.size) throw Error("Missing macOS compiler unit " + id);
}

// Keep the original distribution findings visible even after an internal check.
export function internalMacReport(intake) {
  const issues = new Set([...intake.held, ...intake.restricted]);
  for (const [id] of records)
    if (!issues.delete(id))
      throw Error("Missing underlying macOS restriction " + id);
  return {
    scope: "gpui-macos-internal",
    verified: records.map(([id]) => id),
    unresolved: [...issues].sort(),
  };
}
