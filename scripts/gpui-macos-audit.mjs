// Private inspection of GPUI's Apple Silicon payload. No release authorization.
import {
  registryId,
  sdkHolds,
} from "../experiments/gpui-pods/tests/intake.mjs";
import { isPreviewInventoryOnly, libraryRule } from "./compiler.mjs";
import { macosDistributionHolds, scopes } from "./restrictions.mjs";
const path = "/Contents/MacOS/kubecmdr-desktop";
function controlled(id) {
  return (
    macosDistributionHolds.includes(id) ||
    scopes.has(id) ||
    sdkHolds[id] ||
    isPreviewInventoryOnly(id)
  );
}

// Syft reports cargo-auditable runtime identifiers. Stable Cargo metadata
// can include optional dependencies without a corresponding compiler unit.
export function reviewMacPayload({
  app,
  sha256,
  components,
  packages,
  runtime,
  units,
}) {
  const locked = new Map();
  const local = new Set();
  for (const pkg of packages) {
    const registry = registryId(pkg);
    const id =
      registry ??
      "pkg:cargo/" + pkg.name + "@" + encodeURIComponent(pkg.version);
    if (locked.has(id)) throw Error("Duplicate lock entry " + id);
    locked.set(id, pkg);
    if (!registry) local.add(id);
  }
  if (
    !packages.some((p) => !p.source && p.name === "gpui-pods") ||
    !runtime.size
  )
    throw Error("Missing GPUI runtime graph");
  const files = components.filter((c) => c.type === "file");
  const hashes = files[0]?.hashes?.filter((h) => h.alg === "SHA-256");
  if (
    files.length !== 1 ||
    files[0].name !== app + path ||
    hashes?.length !== 1 ||
    !/^[a-f0-9]{64}$/.test(sha256) ||
    hashes[0].content !== sha256
  )
    throw Error("Syft did not identify the packaged GPUI executable");
  const observed = new Set();
  for (const c of components) {
    if (c.type === "file") continue;
    const pkg = locked.get(c.purl);
    const properties = c.properties ?? [];
    const catalogers = properties.filter(
      (p) => p.name === "syft:package:foundBy",
    );
    const locations = properties.filter((p) =>
      /^syft:location:\d+:path$/.test(p.name),
    );
    if (
      !pkg ||
      c.type !== "library" ||
      c.name !== pkg.name ||
      c.version !== pkg.version ||
      observed.has(c.purl) ||
      catalogers.length !== 1 ||
      catalogers[0].value !== "cargo-auditable-binary-cataloger" ||
      locations.length !== 1 ||
      locations[0].value !== path
    )
      throw Error("Unexpected GPUI artifact component " + c.name);
    observed.add(c.purl);
  }
  for (const id of local)
    if (!observed.delete(id)) throw Error("Missing local package " + id);
  const compiled = new Set(units.map((u) => u.id));
  for (const id of runtime)
    if (!observed.has(id) || !compiled.has(id))
      throw Error("Missing runtime evidence " + id);
  const sorted = [...observed].sort();
  const metadataOnly = sorted.filter((id) => !compiled.has(id));
  return {
    observed: sorted,
    activeControls: [...compiled].filter(controlled).sort(),
    limitedLibraries: [...compiled].filter((id) => libraryRule(id)).sort(),
    metadataOnly,
    controlledMetadataOnly: metadataOnly.filter(controlled),
  };
}
