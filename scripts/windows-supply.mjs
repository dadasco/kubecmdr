// The unsigned hosted PR rehearsal produces no releasable evidence. A manual
// branch build must never reach the preview uploads through this review.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { lstatSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { verifyCandidate } from "./gpui-windows.mjs";
import { desktopPayload } from "./restrictions.mjs";
import { windowsPreflight, windowsEvidence } from "./windows-distribution.mjs";
import {
  bill,
  scanDesktopApp,
  scanDesktopDependencies,
  stageMplSources,
} from "./supply.mjs";
import {
  checkDmgAdvisories as checkAdvisories,
  reviewDesktopArtwork,
} from "./gpui-macos-audit.mjs";

const target = "x86_64-pc-windows-msvc";
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");

export function windowsScanTargets(env, revision, version) {
  if (
    env.GITHUB_ACTIONS !== "true" ||
    env.GITHUB_REPOSITORY !== "dadasco/kubecmdr" ||
    env.RUNNER_OS !== "Windows" ||
    env.RUNNER_ARCH !== "X64" ||
    env.RUNNER_ENVIRONMENT !== "github-hosted" ||
    !/^[0-9a-f]{40}$/.test(revision) ||
    env.GITHUB_SHA !== revision ||
    !/^\d+\.\d+\.\d+$/.test(version)
  )
    throw Error("Unexpected Windows runner or checkout");
  if (
    env.GITHUB_EVENT_NAME === "pull_request" &&
    env.ARTIFACT_KIND === "unsigned" &&
    /^refs\/pull\/\d+\/merge$/.test(env.GITHUB_REF)
  )
    return { ciTargets: [target], verifiedTargets: [] };
  if (
    ["workflow_dispatch", "push"].includes(env.GITHUB_EVENT_NAME) &&
    env.ARTIFACT_KIND === "signed" &&
    env.GITHUB_REF_TYPE === "tag" &&
    env.GITHUB_REF === "refs/tags/v" + version
  )
    return { verifiedTargets: [target] };
  throw Error("Windows distribution requires a protected signed tag build");
}

export async function scanWindows() {
  const revision = execFileSync("git", ["rev-parse", "HEAD"], {
    encoding: "utf8",
  }).trim();
  const targets = windowsScanTargets(
    process.env,
    revision,
    JSON.parse(readFileSync("package.json")).version,
  );
  const out = resolve("target/supply"),
    desktop = resolve("target/windows");
  mkdirSync(out);
  const save = (file, data) =>
    writeFileSync(join(out, file), JSON.stringify(data, null, 2) + "\n", {
      flag: "wx",
    });
  const evidence = "target/compiler/desktop.json";
  const stat = lstatSync(evidence);
  if (!stat.isFile() || stat.size > 8 * 1024 * 1024)
    throw Error("Invalid Windows compiler record");
  const build = JSON.parse(readFileSync(evidence));
  const payload = desktopPayload(desktop, target);
  const proof = windowsPreflight();
  const scan = await scanDesktopApp(desktop, proof.dir);
  const bytes = readFileSync(join(desktop, "portable/kubecmdr.exe"));
  if (sha(bytes) !== payload.sha256)
    throw Error("Portable app changed during scan");
  const candidate = verifyCandidate({
    raw: readFileSync("target/windows-build/candidate.json"),
    expected: process.env.WINDOWS_COMPILE_SHA256,
    revision,
    kind: process.env.ARTIFACT_KIND,
    compiled: readFileSync("target/windows-build/original.exe"),
    portable: bytes,
  });
  if (!isDeepStrictEqual(candidate, build))
    throw Error("Windows compiler evidence changed");
  windowsEvidence(proof, build, bytes, scan.components);
  const artwork = reviewDesktopArtwork(bytes);
  const notices =
    [...proof.compiled, artwork].map((row) => row.body).join("\n\n") +
    "\n\n" +
    stageMplSources(proof.compiled, out) +
    "\n";
  save("desktop-compiler.json", { build, files: payload.hashes });
  save("restricted-graphs.json", proof.graphs);
  // Only deliver the checked bills. Scanner executables and downloaded
  // archives stay in the temporary directory outside both ZIPs.
  const bills = ["app.cdx.json", "dependencies.cdx.json"];
  const contents = [scan, bill(proof.all)].map(
    (data) => JSON.stringify(data, null, 2) + "\n",
  );
  for (const [i, name] of bills.entries())
    writeFileSync(join(proof.dir, name), contents[i], { flag: "wx" });
  const advisories = await scanDesktopDependencies(proof.dir);
  for (const [i, name] of bills.entries()) {
    if (readFileSync(join(proof.dir, name), "utf8") !== contents[i])
      throw Error("Windows bill changed during scan");
    writeFileSync(join(out, name), contents[i], { flag: "wx" });
  }
  checkAdvisories(new Set(proof.all.map((r) => r.id)), advisories);
  if (!isDeepStrictEqual(payload, desktopPayload(desktop, target)))
    throw Error("Windows payload changed during verification");
  const path = join(out, "THIRD-PARTY-NOTICES.txt");
  writeFileSync(path, notices, { flag: "wx" });
  if (sha(readFileSync(path)) !== sha(notices))
    throw Error("Windows notice delivery failed");
  save("report.json", {
    ...targets,
    revision,
    channel: targets.ciTargets ? "windows-pr" : "windows-portable-nsis",
    files: payload.hashes,
    noticesSHA256: sha(notices),
    advisories,
    errors: [],
  });
  console.log(
    "Windows package inventory passed",
    proof.all.length,
    "components,",
    proof.compiled.length,
    "compiled notices",
    targets,
  );
}
