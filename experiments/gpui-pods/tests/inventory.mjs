// Private, lock-wide CycloneDX input for advisory and license review.
// An occurrence in a dependency graph does not establish that the package ships.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { stageMplSources } from "../../../scripts/supply.mjs";
import { libraryRule } from "../../../scripts/compiler.mjs";
import { parse } from "smol-toml";
import { scopes } from "../../../scripts/restrictions.mjs";
import {
  activePackages,
  cargoGraph,
  cargoOptions,
  intakeApprovals,
  isPreviewInventoryOnly,
  cwd,
  registryId,
  sdkHolds,
  targets,
} from "./intake.mjs";

const holds = JSON.parse(
  readFileSync(new URL("../../policy/apple-hold.json", cwd)),
);

function status(id, checksum, license, approvals) {
  const record = holds[id] ?? sdkHolds[id] ?? approvals[id];
  if (!record) return "missing";
  if (!license || record.license !== license || record.integrity !== checksum)
    return "mismatch";
  if (holds[id] || sdkHolds[id]) return "held";
  if (libraryRule(id))
    return record.scope === "gpui-library" &&
      libraryRule(id).integrity === checksum
      ? "library-only"
      : "mismatch";
  if (isPreviewInventoryOnly(id) && !scopes.has(id)) return "lockfile-only";
  if ((scopes.get(id) ?? null) !== (record.scope ?? null)) return "mismatch";

  return scopes.get(id) ?? "matching-record";
}

export function verifyDeclaration(pkg, bytes, license) {
  const name = pkg.name + "-" + pkg.version;
  const path = name + "/Cargo.toml";
  const { package: declared } = parse(
    execFileSync("tar", ["-xOzf", "-", path], {
      input: bytes,
      encoding: "utf8",
    }),
  );
  if (
    declared.name !== pkg.name ||
    declared.version !== pkg.version ||
    (declared.license ?? null) !== (license ?? null)
  )
    throw Error("Archive declaration mismatch for " + name);
}

export function inventory({
  packages,
  metadata,
  graphs,
  approvals,
  archive,
  verifyManifests = false,
}) {
  const roles = Object.entries(graphs).map(([target, { normal, full }]) => {
    const runtime = activePackages(packages, normal);
    const build = activePackages(packages, full);
    for (const id of runtime.keys())
      if (!build.has(id)) throw Error("Incomplete build graph for " + target);
    return { target, runtime, build };
  });
  const manifests = new Map(
    metadata.map((pkg) => [pkg.name + "@" + pkg.version, pkg]),
  );
  if (manifests.size !== metadata.length || manifests.size !== packages.length)
    throw Error("Inconsistent Cargo metadata count");
  const components = [];
  for (const pkg of packages) {
    const { name, version, checksum } = pkg;
    const key = name + "@" + version;
    const manifest = manifests.get(key);
    if (!manifest || (manifest.source ?? null) !== (pkg.source ?? null))
      throw Error("Cargo metadata mismatch for " + key);
    manifests.delete(key);
    const purl = registryId(pkg);
    if (!purl) continue;
    const bytes = archive(pkg);
    if (createHash("sha256").update(bytes).digest("hex") !== checksum)
      throw Error("Archive checksum mismatch for " + key);
    const { license } = manifest;
    if (verifyManifests) verifyDeclaration(pkg, bytes, license);
    const properties = [
      {
        name: "kubecmdr:intake",
        value: status(purl, checksum, license, approvals),
      },
    ];
    for (const { target, runtime, build } of roles)
      if (build.has(purl))
        properties.push({
          name: "kubecmdr:" + target,
          value: runtime.has(purl) ? "normal" : "build-only",
        });
    if (manifest.targets.some((t) => t.kind.includes("custom-build")))
      properties.push({ name: "kubecmdr:build-script", value: "declared" });
    components.push({
      type: "library",
      name,
      version,
      purl,
      hashes: [{ alg: "SHA-256", content: checksum }],
      ...(license ? { licenses: [{ license: { name: license } }] } : {}),
      properties,
    });
  }
  return { bomFormat: "CycloneDX", specVersion: "1.5", version: 1, components };
}

// Include every MPL version in the lock, even if it is only a build tool or
// absent from all three graphs. Keep each private review in a fresh directory.
export function stagePreviewSources(bill, cache, parent) {
  const sources = bill.components
    .filter((c) => c.licenses?.[0].license.name === "MPL-2.0")
    .map((c) => ({
      id: c.purl,
      license: "MPL-2.0",
      integrity: c.hashes[0].content,
    }));
  if (!sources.length) return null;
  mkdirSync(parent, { recursive: true });
  const dir = mkdtempSync(join(parent, "gpui-review-"));
  try {
    stageMplSources(sources, dir, cache);
    return dir;
  } catch (error) {
    rmSync(dir, { recursive: true, force: true });
    throw error;
  }
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: { "stage-mpl": { type: "boolean" } },
  });
  const packages = parse(
    readFileSync(new URL("Cargo.lock", cwd), "utf8"),
  ).package;
  const approvals = intakeApprovals();
  const options = cargoOptions();
  const metadata = JSON.parse(
    execFileSync(
      "cargo",
      [
        "metadata",
        "--locked",
        "--offline",
        "--all-features",
        "--format-version=1",
      ],
      options,
    ),
  ).packages;
  const graphs = Object.fromEntries(
    targets.map((target) => [
      target,
      {
        normal: cargoGraph(target, "normal,no-proc-macro"),
        full: cargoGraph(target),
      },
    ]),
  );
  const cache = join(
    options.env.CARGO_HOME,
    "registry/cache/index.crates.io-1949cf8c6b5b557f",
  );
  const archive = ({ name, version }) =>
    readFileSync(join(cache, name + "-" + version + ".crate"));
  const bill = inventory({
    packages,
    metadata,
    graphs,
    approvals,
    archive,
    verifyManifests: values["stage-mpl"],
  });
  if (values["stage-mpl"]) {
    const dir = stagePreviewSources(bill, cache, "target");
    console.error(dir ? "Private MPL sources in " + dir : "No MPL sources");
  }
  console.log(JSON.stringify(bill, null, 2));
}
