// Windows x64 only. Keep the general policy and the two desktop reviews independent.
import { createHash } from "node:crypto";
import { readFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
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
  windowsGraphs,
  verifyWindowsInventoryRestrictions,
} from "./restrictions.mjs";
import { verifiedLockInventory } from "./gpui-macos-inventory.mjs";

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
