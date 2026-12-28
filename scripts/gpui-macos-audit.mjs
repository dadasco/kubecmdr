// Inspect GPUI's Apple Silicon payload. Only the protected workflow can stage a release.
import {
  activePackages,
  cargoGraph,
  registryId,
  sdkHolds,
} from "../experiments/gpui-pods/tests/intake.mjs";
import {
  executableCodeHash,
  isPreviewInventoryOnly,
  libraryRule,
} from "./compiler.mjs";
import {
  graphHash,
  desktopPayload,
  macosDistributionHolds,
  scopes,
} from "./restrictions.mjs";
import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  readFileSync,
  writeFileSync,
  mkdtempSync,
  mkdirSync,
} from "node:fs";
import { join, resolve } from "node:path";
import { parseArgs, isDeepStrictEqual } from "node:util";
import { createHash } from "node:crypto";
import { localEnv, stagePreview, verifyReviewImage } from "./bundle-gpui.mjs";

import {
  artworkSource,
  findings,
  stageMplSources,
  scanMacApp,
  bill,
  scanMacDependencies,
} from "./supply.mjs";
import { checkDmgHoldEvidence } from "./gpui-macos-hold.mjs";
import { embeddedPackages } from "./gpui-macos-embedded.mjs";
import {
  checkDmgGraph,
  checkDmgApple,
  checkDmgIdentifiers,
  checkDmgCompiled,
  checkDmgEmbedded,
} from "./gpui-macos-distribution.mjs";
import { inspectDesktop } from "../experiments/gpui-pods/tests/desktop-intake.mjs";
import {
  compiledMacNotices,
  noticeInputs,
} from "../experiments/gpui-pods/tests/notices.mjs";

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

const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");

export function reviewMacArtwork(bytes, payload) {
  const icon = readFileSync(
    new URL("../src-tauri/icons/icon.icns", import.meta.url),
  );
  if (
    !bytes.includes(icon) ||
    payload.hashes["Contents/Resources/icon.icns"] !== hash(icon)
  )
    throw Error("Incomplete DMG artwork or credits");
  return reviewDesktopArtwork(bytes);
}

export function reviewDesktopArtwork(bytes) {
  const root = resolve(import.meta.dirname, "..");
  const read = (name) => readFileSync(join(root, name));
  const source = artworkSource(root);
  const errors = findings(
    [source],
    [],
    JSON.parse(read("policy/dependencies.json")),
    new Date().toISOString().slice(0, 10),
    [],
  );
  if (errors.length) throw Error(errors.join("\n"));
  const svgs = Object.values(
    JSON.parse(read("experiments/gpui-pods/assets/lucide.json")),
  );
  if (
    svgs.length !== 54 ||
    svgs.some((svg) => !bytes.includes(svg)) ||
    !bytes.includes(source.notice) ||
    !bytes.includes(read("src/port-side.svg"))
  )
    throw Error("Incomplete DMG artwork or credits");
  return {
    ...source,
    body: [source.id, source.license, source.attribution, source.notice].join(
      "\n",
    ),
  };
}

export function macRuntimeEvidence(graph, units, localUnits) {
  const evidence = new Set(
    [...units, ...localUnits]
      .filter((u) => u.kind === "lib" || u.kind === "bin")
      .map(
        (u) =>
          decodeURIComponent(u.id.slice(10)) +
          " " +
          [...u.features].sort().join(","),
      ),
  );
  const runtime = new Set();
  for (const line of graph.trim().split(/\r?\n/)) {
    const match =
      /^([\w-]+) v(\S+)(?: \(.*\))? features=([^ ]*)(?: \(\*\))?$/.exec(line);
    if (!match) throw Error("Invalid DMG runtime graph entry");
    const key =
      match[1] + "@" + match[2] + " " + match[3].split(",").sort().join(",");
    if (!evidence.has(key))
      throw Error("Missing DMG runtime feature evidence for " + key);
    runtime.add(key);
  }
  const entries = [...runtime].sort();
  return { entries, sha256: graphHash(entries) };
}

export function checkDmgAdvisories(ids, reports) {
  const errors = [];
  for (const { file, matches } of reports)
    for (const { id, finding, severity } of matches) {
      if (
        !ids.has(id) ||
        typeof finding !== "string" ||
        !finding.trim() ||
        !["Negligible", "Low", "Medium"].includes(severity)
      )
        errors.push([file, id, finding, severity].join(" "));
    }
  if (errors.length)
    throw Error("Desktop advisory review required: " + errors.join("\n"));
}

// Normalize signatures on disposable copies only. Removing a signature alone
// can leave different __LINKEDIT allocation sizes in otherwise identical files.
export function compareSignedProgram(binary, app, work) {
  const temp = mkdtempSync(join(work, "compare-"));
  const hashes = [binary, join(app, "Contents/MacOS/kubecmdr-desktop")].map(
    (path, i) => {
      const file = join(temp, String(i));
      copyFileSync(path, file);
      for (const args of [
        ["--remove-signature"],
        [
          "--force",
          "--timestamp=none",
          "--identifier",
          "app.kubecmdr.desktop",
          "--sign",
          "-",
        ],
      ])
        execFileSync("/usr/bin/codesign", [...args, file], {
          env: localEnv(process.env),
        });
      return hash(readFileSync(file));
    },
  );
  if (hashes[0] !== hashes[1])
    throw Error("Mac program changed beyond its signature");
  return hashes[0];
}

async function inspectPreview(archivePath, dmg, grypeArchive) {
  if (process.platform !== "darwin" || process.arch !== "arm64")
    throw Error("Run on Apple Silicon");
  const root = resolve(import.meta.dirname, "../target");
  mkdirSync(root, { recursive: true });
  const dir = mkdtempSync(join(root, "gpui-dmg-review-"));
  const env = {
    ...localEnv(process.env),
    CARGO_TARGET_DIR: join(dir, "cargo"),
    MACOSX_DEPLOYMENT_TARGET: "13.0",
  };
  const build = inspectDesktop({ internalOnly: true, auditable: true, env });
  if (build.blocked) throw Error("Blocked desktop intake");
  const app = stagePreview(build.binary, env, { dmg });
  const review = await auditMacApp({
    build,
    app,
    dir,
    archivePath,
    grypeArchive,
    verifyImage: dmg ? () => verifyReviewImage(app, env) : undefined,
  });
  writeFileSync(
    join(dir, "review.json"),
    JSON.stringify({ ...review, previewOnly: true }, null, 2) + "\n",
  );
  console.log("Private GPUI DMG review", dir);
}

export async function auditMacApp({
  build,
  app,
  dir,
  archivePath,
  grypeArchive,
  verifyImage,
}) {
  const { report, blocked, packages, graph, binary, localUnits } = build;
  const save = (name, data) =>
    writeFileSync(
      join(dir, name + ".json"),
      JSON.stringify(data, null, 2) + "\n",
    );
  if (blocked) throw Error("Blocked desktop intake");
  const { target, units } = report;
  const active = activePackages(packages, graph);
  const normal = cargoGraph(target, "normal,no-proc-macro");
  const runtime = new Set(activePackages(packages, normal).keys());
  const runtimeEvidence = macRuntimeEvidence(normal, units, localUnits);
  const { compiled, digests } = compiledMacNotices(
    noticeInputs(packages),
    active,
  );
  const lock = new Map(
    packages.filter((p) => p.source).map((p) => [registryId(p), p.checksum]),
  );
  const locals = new Set(
    packages
      .filter((p) => !p.source)
      .map((p) => "pkg:cargo/" + p.name + "@" + encodeURIComponent(p.version)),
  );
  const payload = desktopPayload(app, target);
  const raw = readFileSync(binary),
    bytes = readFileSync(app + path);
  if (
    hash(raw) !== report.binarySHA256 ||
    hash(bytes) !== payload.sha256 ||
    executableCodeHash(raw, target) !== executableCodeHash(bytes, target) ||
    !isDeepStrictEqual(embeddedPackages(raw), embeddedPackages(bytes))
  )
    throw Error("Packaged GPUI executable differs from compiler evidence");
  const programSHA256 = compareSignedProgram(binary, app, dir);
  const scan = await scanMacApp(app, dir, archivePath);
  if (!isDeepStrictEqual(payload, desktopPayload(app, target)))
    throw Error("App changed during scan");
  const audit = reviewMacPayload({
    app,
    ...payload,
    components: scan.components,
    packages,
    runtime,
    units,
  });
  const evidence = {
    ...audit,
    target,
    channel: "direct-dmg",
    lock,
    units,
    active,
    runtime,
    digests,
  };
  checkDmgGraph(evidence, runtimeEvidence.entries);
  const apple = checkDmgApple(evidence);
  const embedded = embeddedPackages(bytes);
  const checks = {
    apple,
    appleHold: checkDmgHoldEvidence(evidence, apple, embedded),
    gpui: checkDmgCompiled(evidence, compiled),
    identifiers: checkDmgIdentifiers(evidence),
    buildIdentifiers: checkDmgEmbedded(evidence, embedded, locals),
  };
  const diskImage = verifyImage?.();
  if (!isDeepStrictEqual(payload, desktopPayload(app, target)))
    throw Error("App changed during verification");
  const artwork = reviewMacArtwork(bytes, payload);
  const sourceNote = stageMplSources(compiled, dir);
  const notices =
    [...compiled, artwork].map((row) => row.body).join("\n\n") +
    "\n\n" +
    sourceNote +
    "\n";
  writeFileSync(join(dir, "THIRD-PARTY-NOTICES.txt"), notices);
  save("app.cdx", scan);
  const dependencies = [
    ...compiled,
    artwork,
    ...[...checks.identifiers, ...checks.buildIdentifiers].map((id) => ({
      id,
    })),
  ];
  save("dependencies.cdx", bill(dependencies));
  const advisories = await scanMacDependencies(dir, grypeArchive);
  save("advisories", advisories);
  checkDmgAdvisories(
    new Set([...dependencies.map((d) => d.id), ...locals]),
    advisories,
  );
  const review = {
    advisories,
    programSHA256,
    diskImage,
    app,
    payload,
    artwork: artwork.id,
    noticesSHA256: hash(notices),
    report,
    audit,
    checks,
    active: [...active.keys()].sort(),
    runtimeEvidence,
    runtime: [...runtime].sort(),
  };
  return review;
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: {
      "grype-archive": { type: "string" },
      dmg: { type: "boolean" },
      "syft-archive": { type: "string" },
    },
  });
  await inspectPreview(
    values["syft-archive"],
    values.dmg,
    values["grype-archive"],
  );
}
