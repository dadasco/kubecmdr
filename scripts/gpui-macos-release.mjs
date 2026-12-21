// The protected job keeps build records and scanner tools outside the upload.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  mkdtempSync,
  appendFileSync,
  cpSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { basename, join, resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { inspectDesktop } from "../experiments/gpui-pods/tests/desktop-intake.mjs";
import { auditMacApp } from "./gpui-macos-audit.mjs";
import { localEnv, stagePreview } from "./bundle-gpui.mjs";
import { desktopPayload } from "./restrictions.mjs";
import { validDesktopClient } from "./check-desktop-oauth.mjs";

const root = resolve(import.meta.dirname, "..");
const read = (file) => JSON.parse(readFileSync(file));
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const target = "aarch64-apple-darwin";

export function requireMacRelease(env, revision, version) {
  if (
    env.GITHUB_ACTIONS !== "true" ||
    env.RUNNER_OS !== "macOS" ||
    env.RUNNER_ARCH !== "ARM64" ||
    !/^[0-9a-f]{40}$/.test(revision) ||
    env.GITHUB_SHA !== revision ||
    !/^\d+\.\d+\.\d+$/.test(version) ||
    !(
      (env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
        env.GITHUB_REF === "refs/heads/main") ||
      (env.GITHUB_EVENT_NAME === "push" &&
        env.GITHUB_REF === "refs/tags/v" + version)
    )
  )
    throw Error("Unexpected Mac release ref, checkout or builder");
}
export function candidatePaths(base) {
  const work = join(base, "target/macos-private");
  const bundle = join(base, "target/release/bundle");
  return {
    work,
    bundle,
    app: join(bundle, "macos/kubecmdr.app"),
    trace: join(work, "cargo.jsonl"),
    proof: join(work, "candidate.json"),
  };
}

export async function buildMacCandidate(base, revision, oauth, scanners = {}) {
  if (!validDesktopClient(oauth)) throw Error("Invalid Desktop OAuth client");
  const { work, app, bundle, trace, proof } = candidatePaths(base);
  mkdirSync(join(base, "target/release"), { recursive: true });
  mkdirSync(work, { mode: 0o700 });
  mkdirSync(bundle);
  const env = {
    ...localEnv(process.env),
    MACOSX_DEPLOYMENT_TARGET: "13.0",
    CARGO_TARGET_DIR: join(work, "cargo"),
  };
  let build;
  try {
    build = inspectDesktop({
      internalOnly: true,
      auditable: true,
      env: { ...env, KUBECMDR_DESKTOP_OAUTH_JSON: oauth },
    });
  } catch {
    throw Error("Native GPUI release compilation or intake failed");
  }
  if (
    build.blocked ||
    build.report.target !== target ||
    !readFileSync(build.binary).includes(oauth)
  )
    throw Error("Missing GPUI release compiler evidence or Desktop client");
  writeFileSync(trace, build.log, { mode: 0o600, flag: "wx" });
  const staged = stagePreview(build.binary, env, { product: true });
  cpSync(staged, app, { recursive: true, errorOnExist: true, force: false });
  const review = await auditMacApp({ build, app, dir: work, ...scanners });
  const record = {
    revision,
    traceSHA256: digest(build.log),
    binarySHA256: build.report.binarySHA256,
    payload: review.payload,
    noticesSHA256: review.noticesSHA256,
  };
  writeFileSync(proof, JSON.stringify(record), { mode: 0o600, flag: "wx" });
  return digest(readFileSync(proof));
}

export function readCandidate(base, revision, expected) {
  const { proof, trace, work, app } = candidatePaths(base);
  const bytes = readFileSync(proof);
  if (!/^[a-f0-9]{64}$/.test(expected) || expected !== digest(bytes))
    throw Error("Changed Mac candidate evidence");
  const record = JSON.parse(bytes);
  const log = readFileSync(trace, "utf8");
  if (record.revision !== revision || record.traceSHA256 !== digest(log))
    throw Error("Changed Mac revision or compiler trace");
  const build = inspectDesktop({ internalOnly: true, compilerLog: log });
  if (
    build.blocked ||
    build.binary !== join(work, "cargo", target, "release/kubecmdr-gpui") ||
    build.report.binarySHA256 !== record.binarySHA256
  )
    throw Error("Changed GPUI compiler output");
  return { app, work, build, record };
}

export function verifyUnsigned(candidate) {
  if (
    !isDeepStrictEqual(
      desktopPayload(candidate.app, target),
      candidate.record.payload,
    )
  )
    throw Error("Mac app changed before signing");
}

export function releaseContext() {
  const oauth = process.env.KUBECMDR_DESKTOP_OAUTH_JSON;
  delete process.env.KUBECMDR_DESKTOP_OAUTH_JSON;
  const run = (cmd, args) =>
    execFileSync(cmd, args, {
      cwd: root,
      env: localEnv(process.env),
      encoding: "utf8",
    }).trim();
  run(process.execPath, ["scripts/restrictions.mjs", "--check-macos"]);
  const revision = run("git", ["rev-parse", "HEAD"]);
  const version = read(join(root, "package.json")).version;
  requireMacRelease(process.env, revision, version);
  if (read(join(root, "src-tauri/tauri.conf.json")).version !== version)
    throw Error("Mismatched Mac package versions");
  return { revision, version, oauth };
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
      return digest(readFileSync(file));
    },
  );
  if (hashes[0] !== hashes[1])
    throw Error("Mac program changed beyond its signature");
  return hashes[0];
}

export function checkedMacImage(image, expected) {
  if (
    !/^[a-f0-9]{64}$/.test(expected) ||
    expected !== digest(readFileSync(image))
  )
    throw Error("Changed Mac disk image");
  return { image: basename(image), sha256: expected };
}

export function stageMacDelivery({
  dir,
  out,
  app,
  review,
  revision,
  programSHA256,
}) {
  // Only the two Syft display names contain the absolute scan path.
  const scan = read(join(dir, "app.cdx.json"));
  const files = scan.components.filter((c) => c.type === "file");
  if (
    scan.metadata.component.name !== app ||
    files.length !== 1 ||
    files[0].name !== app + "/Contents/MacOS/kubecmdr-desktop"
  )
    throw Error("Unexpected Mac SBOM paths");
  scan.metadata.component.name = basename(app);
  files[0].name = basename(app) + "/Contents/MacOS/kubecmdr-desktop";
  const bytes = JSON.stringify(scan, null, 2);
  if (bytes.includes(app)) throw Error("Private path in Mac inventory");
  const notices = readFileSync(join(dir, "THIRD-PARTY-NOTICES.txt"));
  if (digest(notices) !== review.noticesSHA256)
    throw Error("Changed Mac notices");
  mkdirSync(out);
  writeFileSync(join(out, "desktop.cdx.json"), bytes + "\n");
  writeFileSync(join(out, "THIRD-PARTY-NOTICES.txt"), notices);
  for (const name of ["dependencies.cdx.json", "advisories.json"])
    copyFileSync(join(dir, name), join(out, name));
  const mpl = join(out, "MPL-SOURCES");
  mkdirSync(mpl);
  for (const name of [
    "LICENSE.txt",
    "README.txt",
    "SHA256SUMS",
    "cbindgen-0.28.0.crate",
    "option-ext-0.2.0.crate",
  ])
    copyFileSync(join(dir, "MPL-SOURCES", name), join(mpl, name));
  const expected = ["cbindgen-0.28.0.crate", "option-ext-0.2.0.crate"]
    .map((name) => digest(readFileSync(join(mpl, name))) + "  " + name)
    .sort();
  if (
    !isDeepStrictEqual(
      readFileSync(join(mpl, "SHA256SUMS"), "utf8")
        .trimEnd()
        .split("\n")
        .sort(),
      expected,
    )
  )
    throw Error("Incomplete DMG source delivery");
  const {
    report,
    payload,
    noticesSHA256,
    diskImage,
    runtimeEvidence,
    advisories,
  } = review;
  writeFileSync(
    join(out, "desktop-compiler.json"),
    JSON.stringify(
      {
        target: report.target,
        lockSHA256: report.lockSHA256,
        binarySHA256: report.binarySHA256,
        units: report.units,
        files: payload.hashes,
        programSHA256,
        runtimeEvidence,
      },
      null,
      2,
    ) + "\n",
  );
  writeFileSync(
    join(out, "report.json"),
    JSON.stringify(
      {
        revision,
        channel: "direct-dmg",
        verifiedTargets: [target],
        diskImage,
        noticesSHA256,
        advisories,
        errors: [],
      },
      null,
      2,
    ) + "\n",
  );
}

async function verifyMacRelease(revision, version) {
  const { app, work, build, record } = readCandidate(
    root,
    revision,
    process.env.MACOS_CANDIDATE_SHA256,
  );
  const image = join(
    candidatePaths(root).bundle,
    "dmg",
    "kubecmdr_" + version + "_aarch64.dmg",
  );
  const expected = process.env.MACOS_NOTARIZED_SHA256;
  const diskImage = checkedMacImage(image, expected);
  const run = (script, ...args) =>
    execFileSync("bash", [script, ...args], {
      cwd: root,
      env: { ...localEnv(process.env), VERSION: version },
      stdio: "inherit",
    });
  run("scripts/verify-gpui-signature.sh", "notarized");
  const programSHA256 = compareSignedProgram(build.binary, app, work);
  const dir = mkdtempSync(join(work, "final-"));
  writeFileSync(image + ".sha256", expected + "  " + diskImage.image + "\n", {
    flag: "wx",
  });
  const review = await auditMacApp({
    build,
    app,
    dir,
    verifyImage() {
      run("scripts/verify-dmg.sh", image);
      return checkedMacImage(image, expected);
    },
  });
  for (const name of ["Contents/Info.plist", "Contents/Resources/icon.icns"])
    if (review.payload.hashes[name] !== record.payload.hashes[name])
      throw Error("Changed Mac bundle resource " + name);
  if (review.noticesSHA256 !== record.noticesSHA256)
    throw Error("Mac notices differ from pre-signing evidence");
  stageMacDelivery({
    dir,
    out: join(root, "target/supply"),
    app,
    review,
    revision,
    programSHA256,
  });
  checkedMacImage(image, expected);
}

if (import.meta.main) {
  const { revision, version, oauth } = releaseContext();
  if (process.argv.length !== 3) throw Error("Expected Mac release stage");
  switch (process.argv[2]) {
    case "build": {
      const proof = await buildMacCandidate(root, revision, oauth);
      appendFileSync(process.env.GITHUB_OUTPUT, "sha256=" + proof + "\n");
      break;
    }
    case "verify":
      await verifyMacRelease(revision, version);
      break;
    case "check":
      verifyUnsigned(
        readCandidate(root, revision, process.env.MACOS_CANDIDATE_SHA256),
      );
      break;
    default:
      throw Error("Unknown Mac release stage");
  }
}
