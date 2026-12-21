// Rights for the compiled GPUI application in a direct Apple Silicon DMG.
// No authority to publish, ship sources or approve other packaging channels.
import { readFileSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";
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
