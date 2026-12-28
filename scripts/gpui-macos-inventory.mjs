// Private, lock-only evidence. No distribution inputs or release outputs.
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { parseArgs } from "node:util";
import { parse } from "smol-toml";
import {
  cwd,
  registryId,
  sdkHolds,
} from "../experiments/gpui-pods/tests/intake.mjs";
import {
  noticeInputs,
  previewRows,
  appleNotices,
} from "../experiments/gpui-pods/tests/notices.mjs";
import { verifyGrants } from "./verification.mjs";
import {
  verifyMacInventoryRestrictions,
  macosDistributionHolds,
} from "./restrictions.mjs";
import { checkDmgAdvisories } from "./gpui-macos-audit.mjs";
import {
  bill,
  consolidate,
  findings,
  inventoryFromLocks,
  loadAttributions,
  scanMacLocks,
  supplement,
  vendoredInventory,
} from "./supply.mjs";

const policy = (name) =>
  JSON.parse(
    readFileSync(new URL("../policy/" + name + ".json", import.meta.url)),
  );
const lock = (url) => parse(readFileSync(url, "utf8")).package;
function intakeRecords() {
  const input = noticeInputs(lock(new URL("Cargo.lock", cwd)));
  const rows = previewRows({
    ...input,
    policy: policy("gpui-intake/dependencies"),
    catalog: policy("gpui-intake/attributions"),
  });
  const apple = appleNotices(input);
  for (const id of Object.keys(sdkHolds)) rows.push(apple.records.get(id));
  return rows;
}

// GPUI-specific records cannot replace checks for a shared root package.
// Keep the full set, including vendored copies, in the advisory inventory.
export function checkInventoryScopes(rows, records, shared) {
  const pending = new Map();
  for (const entry of records) {
    if (
      !entry ||
      shared.has(entry.id) ||
      pending.has(entry.id) ||
      entry.coverage ||
      !entry.notice?.trim() ||
      !entry.attribution?.trim()
    )
      throw Error("Invalid GPUI inventory evidence");
    pending.set(entry.id, entry);
  }
  const ordinary = [],
    seen = new Set();
  for (const row of rows) {
    const record = pending.get(row.id);
    if (!record) {
      ordinary.push(row);
      continue;
    }
    if (
      row.coverage ||
      row.license !== record.license ||
      row.integrity !== record.integrity ||
      (!row.vendored && seen.has(row.id))
    )
      throw Error("Inconsistent GPUI inventory " + row.id);
    if (!row.vendored) seen.add(row.id);
  }
  if (seen.size !== pending.size) throw Error("Missing locked GPUI inventory");
  return ordinary;
}

export function verifiedLockInventory(verifyGraphs) {
  const base = policy("dependencies");
  const credits = { ...loadAttributions(), ...base.evidence };
  const rows = inventoryFromLocks(credits);
  verifyGrants(rows, base.approvals);
  rows.push(...vendoredInventory(base.vendored, rows));
  for (const row of rows) supplement(row, credits[row.id]);
  const graphs = verifyGraphs(
    rows,
    base.approvals,
    mkdtempSync(join(tmpdir(), "gpui-graphs-")),
  );
  const shared = new Set([
    ...lock("Cargo.lock")
      .filter((p) => p.source)
      .map(registryId),
    ...Object.keys(base.approvals),
    ...macosDistributionHolds,
  ]);
  const records = intakeRecords();
  const ordinary = checkInventoryScopes(rows, records, shared);
  const errors = findings(
    ordinary,
    [],
    base,
    new Date().toISOString().slice(0, 10),
    [],
  );
  if (errors.length) throw Error(errors.join("\n"));
  const all = consolidate(rows);
  if (all.some((row) => row.conflict))
    throw Error("Conflicting locked inventory");
  return { all, graphs, records };
}

async function inventory(grypeArchive) {
  const { all, graphs, records } = verifiedLockInventory(
    verifyMacInventoryRestrictions,
  );
  const root = resolve("target");
  mkdirSync(root, { recursive: true });
  const dir = mkdtempSync(join(root, "mac-lock-evidence-"));
  const save = (file, data) =>
    writeFileSync(join(dir, file), JSON.stringify(data, null, 2) + "\n");
  save("dependencies.cdx.json", bill(all));
  const advisories = await scanMacLocks(dir, grypeArchive);
  save("report.json", {
    verifiedTargets: [],
    graphs,
    macosDistributionHolds,
    sdkHolds: Object.keys(sdkHolds),
    advisories,
  });
  checkDmgAdvisories(new Set(all.map((r) => r.id)), advisories);
  console.log(
    "Private Mac inventory verified",
    all.length,
    "components,",
    records.length,
    "GPUI records,",
    dir,
  );
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: { "grype-archive": { type: "string" } },
  });
  await inventory(values["grype-archive"]);
}
