// Rights for the compiled GPUI application in a direct Apple Silicon DMG.
// No authority to publish, ship sources or approve other packaging channels.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";
import { reviewGraph, graphHash } from "./restrictions.mjs";
import { checkMacUnits, checkMacNotices } from "./gpui-macos.mjs";

const read = (name) =>
  JSON.parse(
    readFileSync(
      new URL("../policy/gpui-intake/" + name + ".json", import.meta.url),
    ),
  );
const policy = read("macos-dmg");
const internal = read("macos-development").approvals;
function requireChannel({ channel, target }) {
  if (
    channel !== "direct-dmg" ||
    channel !== policy.channel ||
    target !== "aarch64-apple-darwin" ||
    target !== policy.target
  )
    throw Error("Outside direct Apple Silicon DMG scope");
}
function approved(id, lock) {
  const entry = policy.approvals[id];
  if (
    !entry ||
    !policy.allowed.includes(entry.license) ||
    entry.integrity !== lock.get(id)
  )
    throw Error("Unreviewed DMG dependency " + id);
  return entry;
}
export function checkDmgApple(evidence) {
  requireChannel(evidence);
  const { target, lock, runtime, observed, units, activeControls, digests } =
    evidence;
  const apple = Object.keys(internal).sort();
  if (!isDeepStrictEqual([...activeControls].sort(), apple))
    throw Error("Changed DMG Apple dependency set");
  // Both scopes must independently cover the same compiler units and notices.
  checkMacUnits(target, units);
  checkMacNotices(digests);
  for (const id of apple) {
    const pin = approved(id, lock);
    if (
      !isDeepStrictEqual(pin, {
        ...internal[id],
        scope: "dmg-apple-library",
      }) ||
      !pin.license.split(" OR ").includes(pin.selected) ||
      !runtime.has(id) ||
      !observed.includes(id)
    )
      throw Error("Unverified Apple DMG record " + id);
  }
  return apple;
}

export function checkDmgIdentifiers(evidence) {
  requireChannel(evidence);
  const { lock, active, runtime, units, metadataOnly, observed } = evidence;
  const expected = Object.keys(policy.approvals)
    .filter((id) => policy.approvals[id].scope === "dmg-identifier-only")
    .sort();
  if (!isDeepStrictEqual([...metadataOnly].sort(), expected))
    throw Error("Changed DMG metadata identifiers");
  const compiled = new Set(units.map((u) => u.id));
  for (const id of expected) {
    const entry = approved(id, lock);
    if (
      "selected" in entry ||
      !observed.includes(id) ||
      active.has(id) ||
      runtime.has(id) ||
      compiled.has(id)
    )
      throw Error("Outside DMG identifier-only scope " + id);
  }
  return expected;
}

const intake = read("dependencies").approvals;
const ordinary = read("../dependencies").approvals;
export function checkDmgRecord(pin, row, units, isRuntime) {
  const ordered = units
    .map(({ kind, features }) => ({ kind, features }))
    .sort((a, b) => {
      const x = [a.kind, ...a.features].join(","),
        y = [b.kind, ...b.features].join(",");
      return x === y ? 0 : x < y ? -1 : 1;
    });
  if (
    pin.scope !== (isRuntime ? "dmg-runtime" : "dmg-build") ||
    pin.integrity !== row.integrity ||
    pin.license !== row.license ||
    createHash("sha256").update(row.body).digest("hex") !==
      pin.noticeBlockSHA256 ||
    !ordered.length ||
    !isDeepStrictEqual(ordered, pin.compilerUnits)
  )
    throw Error("Changed DMG compiler input or credit " + row.id);
}
export function checkDmgCompiled(evidence, compiled) {
  requireChannel(evidence);
  const { lock, active, runtime, observed, units } = evidence;
  const rows = new Map(compiled.map((row) => [row.id, row]));
  const ids = [...active.keys()].sort();
  if (
    !ids.length ||
    rows.size !== compiled.length ||
    !isDeepStrictEqual(ids, [...rows.keys()].sort()) ||
    !isDeepStrictEqual(ids, [...new Set(units.map((u) => u.id))].sort())
  )
    throw Error("Missing DMG compile or notice evidence");
  const checked = [];
  for (const id of ids) {
    const row = rows.get(id);
    if (
      !row.body?.trim() ||
      active.get(id) !== row.integrity ||
      lock.get(id) !== row.integrity
    )
      throw Error("Unverified archive or credit " + id);
    if (internal[id]) continue; // Independently checked by checkDmgApple.
    if (!intake[id]) {
      const base = ordinary[id];
      if (
        !base ||
        base.integrity !== row.integrity ||
        base.license !== row.license ||
        policy.approvals[id]
      )
        throw Error("Missing ordinary DMG approval " + id);
      continue;
    }
    const pin = approved(id, lock);
    const { compilerUnits, noticeBlockSHA256, scope, ...record } = pin;
    const { scope: intakeScope, ...original } = intake[id];
    if (
      (intakeScope && intakeScope !== "gpui-library") ||
      !isDeepStrictEqual(record, original) ||
      observed.includes(id) !== runtime.has(id)
    )
      throw Error("Unexpected DMG intake terms or runtime occurrence " + id);
    checkDmgRecord(
      pin,
      row,
      units.filter((u) => u.id === id),
      runtime.has(id),
    );
    checked.push(id);
  }
  const expected = Object.keys(policy.approvals)
    .filter((id) =>
      ["dmg-runtime", "dmg-build"].includes(policy.approvals[id].scope),
    )
    .sort();
  if (!isDeepStrictEqual(checked, expected))
    throw Error("Changed GPUI DMG dependency set");
  return checked;
}

export function checkDmgEmbedded(evidence, packages, localIds) {
  requireChannel(evidence);
  const { lock, active, runtime, observed, units } = evidence;
  const seen = new Set(),
    compiled = new Set(units.map((u) => u.id));
  const remaining = new Set([...observed, ...localIds]),
    extras = [];
  for (const p of packages) {
    const id = "pkg:cargo/" + p.name + "@" + encodeURIComponent(p.version);
    const local = localIds.has(id);
    if (
      seen.has(id) ||
      p.source !== (local ? "local" : "crates.io") ||
      (!local && !lock.has(id))
    )
      throw Error("Unexpected embedded DMG package " + id);
    seen.add(id);
    if (p.kind === undefined) {
      if (!remaining.delete(id))
        throw Error("Unexpected embedded runtime package " + id);
      continue;
    }
    if (p.kind !== "build" || local || remaining.has(id) || runtime.has(id))
      throw Error("Unexpected embedded DMG role " + id);
    const pin = policy.approvals[id];
    if (pin?.scope === "dmg-build-identifier-only") {
      if (
        active.has(id) ||
        compiled.has(id) ||
        "selected" in approved(id, lock)
      )
        throw Error("Compiled DMG build identifier " + id);
      extras.push(id);
    } else if (!active.has(id) || !compiled.has(id))
      throw Error("Unreviewed DMG build identifier " + id);
  }
  const expected = Object.keys(policy.approvals)
    .filter((id) => policy.approvals[id].scope === "dmg-build-identifier-only")
    .sort();
  if (
    remaining.size ||
    [...active.keys()].some((id) => !seen.has(id)) ||
    !isDeepStrictEqual(extras.sort(), expected)
  )
    throw Error("Incomplete DMG metadata");
  return extras;
}

export function checkDmgGraph(evidence, entries) {
  requireChannel(evidence);
  const digest = graphHash(entries);
  reviewGraph(evidence.target, policy.runtimeGraphSHA256, digest);
  if (
    createHash("sha256").update(entries.join("\n")).digest("hex") !==
    policy.runtimeEntriesSHA256
  )
    throw Error("Unexpected DMG project versions");
  return digest;
}
