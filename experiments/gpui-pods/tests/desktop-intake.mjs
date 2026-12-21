// Shared compiler checks. A standalone diagnostic does not authorize distribution.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import {
  checkMacGraph,
  checkMacNotices,
  checkMacUnits,
  internalMacReport,
} from "../../../scripts/gpui-macos.mjs";
import { appleNotices, noticeInputs } from "./notices.mjs";
import { parse } from "smol-toml";
import { binaryArgs, desktopArtifact } from "../../../scripts/build-gpui.mjs";
import {
  gpuiFeatures,
  checkLibraryUnit,
  checkInventoryEdges,
} from "../../../scripts/compiler.mjs";
import {
  activePackages,
  cargoGraph,
  cargoOptions,
  cwd,
  intakeApprovals,
  registryId,
  reviewGraph,
} from "./intake.mjs";

const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");

// Choose the corresponding review graph. The build separately pins the ABI.
export function desktopTarget(bytes) {
  if (
    bytes.length >= 16 &&
    bytes.readUInt32LE(0) === 0xfeedfacf &&
    bytes.readUInt32LE(4) === 0x0100000c &&
    bytes.readUInt32LE(12) === 2
  )
    return "aarch64-apple-darwin";
  if (bytes.length >= 64 && bytes.readUInt16LE(0) === 0x5a4d) {
    const pe = bytes.readUInt32LE(60);
    if (
      pe >= 64 &&
      pe + 26 <= bytes.length &&
      bytes.readUInt32LE(pe) === 0x4550 &&
      bytes.readUInt16LE(pe + 4) === 0x8664 &&
      bytes.readUInt16LE(pe + 24) === 0x20b
    )
      return "x86_64-pc-windows-msvc";
  }
  throw Error("Unexpected desktop executable format");
}

export function compareUnits(packages, graph, messages, localUnits = []) {
  const end = messages.at(-1);
  if (end?.reason !== "build-finished" || end.success !== true)
    throw Error("Incomplete desktop build");
  const active = activePackages(packages, graph);
  const expected = new Map();
  const local = new Set();
  for (const pkg of packages) {
    const id = registryId(pkg);
    const name = pkg.name + "@" + pkg.version;
    if (!id) local.add(name);
    else if (active.has(id)) expected.set(pkg.source + "#" + name, id);
  }
  const units = [];
  const seen = new Set();
  let roots = 0;
  for (const msg of messages.slice(0, -1)) {
    if (msg.reason === "build-finished") throw Error("Multiple desktop builds");
    if (msg.reason !== "compiler-artifact") continue;
    const { package_id, features, profile, target } = msg;
    const [kind] = target.kind;
    if (
      target.kind.length !== 1 ||
      profile.test !== false ||
      !Array.isArray(features) ||
      !features.every((f) => typeof f === "string") ||
      !["lib", "proc-macro", "custom-build", "bin"].includes(kind)
    )
      throw Error("Unexpected desktop compiler unit");
    const id = expected.get(package_id);
    if (id && kind !== "bin") {
      checkLibraryUnit(id, msg);
      units.push({ id, kind, features });
      if (kind !== "custom-build") seen.add(id);
      continue;
    }
    const [path, version] = package_id.split("#");
    if (!version) throw Error("Missing compiler package version");
    const name = version.includes("@")
      ? version
      : path.split("/").at(-1) + "@" + version;
    if (!path.startsWith("path+file:") || !local.has(name))
      throw Error("Compiler package outside the locked desktop graph");
    if (kind === "bin" || kind === "lib")
      localUnits.push({ id: "pkg:cargo/" + name, kind, features });
    if (kind === "bin") {
      if (
        !name.startsWith("gpui-pods@") ||
        target.name !== "kubecmdr-gpui" ||
        profile.opt_level !== "2" ||
        !msg.executable ||
        JSON.stringify(features) !== JSON.stringify(gpuiFeatures)
      )
        throw Error("Unexpected desktop build profile");
      roots++;
    }
  }
  if (roots !== 1 || seen.size !== active.size)
    throw Error("Incomplete desktop compiler coverage");
  return units;
}

// Inspect intact fixtures only. A negative result says nothing about
// transformed assets or excerpts, including data assembled by font tests.
export function scanAssets(binary, readAsset) {
  const files = [
    "examples/image/app-icon.png",
    "examples/image/arrow_circle.svg",
    "examples/image/black-cat-typing.gif",
    "examples/image/color.svg",
    "examples/image/exif-orientation-rotate-180.jpg",
    "examples/svg/dragon.svg",
    "test_fonts/GpuiTestColor.ttf",
  ];
  return files.map((name) => {
    const bytes = readAsset(name);
    if (!bytes.length) throw Error("Empty GPUI asset " + name);
    return { name, sha256: sha(bytes), included: binary.includes(bytes) };
  });
}

const gpui = "gpui-0.3.0";
export function checkAssets(binary, packages, archive) {
  const pkg = packages.find((p) => p.name + "-" + p.version === gpui);
  if (!pkg || !registryId(pkg)) throw Error("Missing pinned GPUI package");
  if (sha(archive) !== pkg.checksum)
    throw Error("GPUI archive checksum mismatch");
  return scanAssets(binary, (name) =>
    execFileSync("tar", ["-xOzf", "-", gpui + "/" + name], {
      input: archive,
      maxBuffer: 8 * 1024 * 1024,
    }),
  );
}

export function inspectDesktop({
  internalOnly = false,
  auditable = false,
  compilerLog,
  env = process.env,
} = {}) {
  const options = cargoOptions(env);
  const target = execFileSync("rustc", ["-vV"], options).match(
    /^host: (\S+)/m,
  )?.[1];
  if (!["aarch64-apple-darwin", "x86_64-pc-windows-msvc"].includes(target))
    throw Error("Run on Apple Silicon or Windows x64 MSVC");
  const lock = readFileSync(new URL("Cargo.lock", cwd));
  const packages = parse(lock.toString()).package;
  const graph = cargoGraph(target);
  checkInventoryEdges(graph);
  const intake = reviewGraph(packages, graph, intakeApprovals());
  if (internalOnly) {
    checkMacGraph(target, graph, activePackages(packages, graph));
    checkMacNotices(appleNotices(noticeInputs(packages)).digests);
  }
  const log =
    compilerLog ??
    execFileSync(
      "cargo",
      [
        ...(auditable ? ["auditable"] : []),
        ...binaryArgs(gpuiFeatures.join(",")),
        "--offline",
        "--target",
        target,
        "--message-format=json-render-diagnostics",
      ],
      {
        ...options,
        stdio: [
          "ignore",
          "pipe",
          env.KUBECMDR_DESKTOP_OAUTH_JSON ? "pipe" : "inherit",
        ],
      },
    );
  const localUnits = [];
  const units = compareUnits(
    packages,
    graph,
    log
      .trim()
      .split(/\r?\n/)
      .map((line) => JSON.parse(line)),
    localUnits,
  );
  const bytes = readFileSync(desktopArtifact(log));
  if (desktopTarget(bytes) !== target)
    throw Error("Wrong executable architecture");
  const libraries = new Set(
    units
      .filter((u) => u.kind === "lib" && u.id.startsWith("pkg:cargo/gpui@"))
      .map((u) => u.id),
  );
  if (libraries.size !== 1 || !libraries.has("pkg:cargo/gpui@0.3.0"))
    throw Error("Recheck assets for the active GPUI version");
  const archive = readFileSync(
    join(
      options.env.CARGO_HOME,
      "registry/cache/index.crates.io-1949cf8c6b5b557f",
      gpui + ".crate",
    ),
  );
  const assets = checkAssets(bytes, packages, archive);
  if (internalOnly) checkMacUnits(target, units);
  const internal = internalOnly ? internalMacReport(intake) : undefined;
  const report = {
    target,
    lockSHA256: sha(lock),
    binarySHA256: sha(bytes),
    assets,
    intake,
    internal,
    units,
  };
  const blocked = Boolean(
    assets.some((asset) => asset.included) ||
    intake.missing.length ||
    (internal
      ? internal.unresolved.length
      : intake.held.length || intake.restricted.length) ||
    intake.mismatch.length,
  );
  return {
    log,
    report,
    blocked,
    packages,
    graph,
    localUnits,
    binary: desktopArtifact(log),
  };
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: { "internal-macos": { type: "boolean" } },
  });
  const internalOnly = values["internal-macos"];
  const { report, blocked } = inspectDesktop({ internalOnly });
  console.log(JSON.stringify(report, null, 2));
  if (blocked) process.exitCode = 1;
}
