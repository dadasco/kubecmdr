// The Windows builder owns the compiler output. Tauri only assembles NSIS.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { inspectDesktop } from "../experiments/gpui-pods/tests/desktop-intake.mjs";
import { localEnv } from "./bundle-gpui.mjs";
import { validDesktopClient } from "./check-desktop-oauth.mjs";
import { checkWindowsBuild } from "./check-windows-binary.mjs";
import { verifyCompiler } from "./compiler.mjs";
import { desktopPayload, matchUnits, runtimeUnits } from "./restrictions.mjs";

const root = resolve(import.meta.dirname, "..");
const target = "x86_64-pc-windows-msvc";
const work = join(root, "target/windows-build");
const original = join(work, "original.exe");
const record = join(work, "candidate.json");
const release = join(work, "release");
const executable = join(release, "kubecmdr.exe");
const out = join(root, "target/windows");
const portable = join(out, "portable/kubecmdr.exe");
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");

export function windowsContext(env, revision, version, oauth) {
  const kind = env.ARTIFACT_KIND;
  const tag =
    kind === "signed" &&
    env.GITHUB_REF_TYPE === "tag" &&
    ["push", "workflow_dispatch"].includes(env.GITHUB_EVENT_NAME) &&
    env.GITHUB_REF === "refs/tags/v" + version;
  const preview =
    ["unsigned", "self-signed"].includes(kind) &&
    env.GITHUB_REF_TYPE === "branch" &&
    env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
    env.GITHUB_REF?.startsWith("refs/heads/");
  const rehearsal =
    kind === "unsigned" &&
    env.GITHUB_EVENT_NAME === "pull_request" &&
    /^refs\/pull\/\d+\/merge$/.test(env.GITHUB_REF);
  if (
    env.GITHUB_ACTIONS !== "true" ||
    env.GITHUB_REPOSITORY !== "dadasco/kubecmdr" ||
    env.RUNNER_OS !== "Windows" ||
    env.RUNNER_ARCH !== "X64" ||
    !/^[0-9a-f]{40}$/.test(revision) ||
    env.GITHUB_SHA !== revision ||
    !/^\d+\.\d+\.\d+$/.test(version) ||
    !(tag || preview || rehearsal)
  )
    throw Error("Unexpected Windows build, checkout or ref");
  if (tag ? !validDesktopClient(oauth) : oauth !== undefined)
    throw Error("Invalid Google Desktop OAuth client or scope");
}

export function compilerRecord(
  { blocked, report, localUnits },
  bytes,
  revision,
  kind,
) {
  if (
    blocked ||
    report.target !== target ||
    report.binarySHA256 !== digest(bytes)
  )
    throw Error("Windows GPUI intake or compiler output mismatch");
  const units = [...report.units, ...localUnits].map(
    ({ id, kind, features }) => {
      const [name, version] = id.slice("pkg:cargo/".length).split("@");
      return { name, version: decodeURIComponent(version), kind, features };
    },
  );
  const evidence = {
    kind: "windows-gpui",
    target,
    lockSHA256: report.lockSHA256,
    sha256: report.binarySHA256,
    features: units.find((u) => u.kind === "bin")?.features,
    units,
  };
  verifyCompiler(evidence, "windows-gpui", digest(bytes));
  return { revision, kind, evidence };
}

function checkedRecord({ raw, expected, revision, kind, compiled }) {
  if (digest(raw) !== expected) throw Error("Changed Windows compiler record");
  const build = JSON.parse(raw);
  if (build.revision !== revision || build.kind !== kind)
    throw Error("Wrong Windows build revision or signing mode");
  verifyCompiler(build.evidence, "windows-gpui", digest(compiled));
  return build.evidence;
}

export function verifyCandidate(input) {
  const evidence = checkedRecord(input);
  checkWindowsBuild(input.compiled, input.portable, input.kind !== "unsigned");
  return { ...evidence, sha256: digest(input.portable) };
}

export function bundleArgs(signCommand) {
  const windows = { webviewInstallMode: { type: "skip" }, signCommand };
  return [
    "bundle",
    "--ci",
    "--no-binary-patching",
    "--config",
    JSON.stringify({ bundle: { windows } }),
    "--bundles",
    "nsis",
  ];
}

function build(revision, kind, oauth) {
  const version = JSON.parse(readFileSync(join(root, "package.json"))).version;
  windowsContext(process.env, revision, version, oauth);
  mkdirSync(join(root, "target"), { recursive: true });
  mkdirSync(work);
  mkdirSync(release);
  const env = {
    ...localEnv(process.env),
    CARGO_TARGET_DIR: join(work, "cargo"),
  };
  let result;
  try {
    result = inspectDesktop({
      auditable: true,
      env: oauth ? { ...env, KUBECMDR_DESKTOP_OAUTH_JSON: oauth } : env,
    });
  } catch (error) {
    if (oauth) throw Error("Windows GPUI release compilation or intake failed");
    throw error;
  }
  const bytes = readFileSync(result.binary);
  if (oauth && !bytes.includes(oauth))
    throw Error("Missing packaged Google Desktop client");
  const candidate = compilerRecord(result, bytes, revision, kind);
  matchUnits(runtimeUnits(work, target, true), candidate.evidence);
  writeFileSync(original, bytes, { flag: "wx" });
  const raw = JSON.stringify(candidate) + "\n";
  writeFileSync(record, raw, { flag: "wx" });
  return digest(raw);
}

async function main() {
  const [step, ...extra] = process.argv.slice(2);
  const oauth = process.env.KUBECMDR_DESKTOP_OAUTH_JSON;
  delete process.env.KUBECMDR_DESKTOP_OAUTH_JSON;
  if (process.platform !== "win32" || process.arch !== "x64" || extra.length)
    throw Error("Run on Windows x64");
  const revision = execFileSync("git", ["rev-parse", "HEAD"], {
    cwd: root,
    encoding: "utf8",
  }).trim();
  const kind = process.env.ARTIFACT_KIND;
  if (step === "distribution") {
    const { windowsPreflight } = await import("./windows-distribution.mjs");
    const { active, graphs } = windowsPreflight();
    console.log(
      "Windows inventory verified",
      active.size,
      "compiled dependencies",
      graphs,
    );
    return;
  }
  if (step === "build") {
    console.log(build(revision, kind, oauth));
    return;
  }
  const raw = readFileSync(record),
    expected = process.env.WINDOWS_COMPILE_SHA256;
  const compiled = readFileSync(original);
  const input = { raw, expected, revision, kind, compiled };
  if (step === "bundle") {
    checkedRecord(input);
    const command =
      kind === "unsigned"
        ? undefined
        : JSON.parse(
            readFileSync(join(process.env.RUNNER_TEMP, "windows-signer.json")),
          );
    if (kind !== "unsigned" && (!command?.cmd || command.args?.at(-1) !== "%1"))
      throw Error("Missing Windows signing command");
    writeFileSync(executable, compiled, { flag: "wx" });
    execFileSync(
      process.execPath,
      [
        join(root, "node_modules/@tauri-apps/cli/tauri.js"),
        ...bundleArgs(command),
      ],
      {
        cwd: root,
        stdio: "inherit",
        env: { ...localEnv(process.env), CARGO_TARGET_DIR: work },
      },
    );
    return;
  }
  if (step !== "check" && step !== "finish")
    throw Error("Unknown Windows packaging stage");
  const evidence = verifyCandidate({
    ...input,
    portable: readFileSync(portable),
  });
  if (step === "check") return;
  const cert = process.env.KUBECMDR_PREVIEW_CERT_SHA256;
  if ((kind === "self-signed") !== (cert !== undefined))
    throw Error("Wrong Windows preview certificate scope");
  const payload = desktopPayload(out, target, cert);
  if (payload.sha256 !== evidence.sha256)
    throw Error("Changed Windows payload");
  const dir = join(root, "target/compiler");
  mkdirSync(dir);
  writeFileSync(join(dir, "desktop.json"), JSON.stringify(evidence) + "\n", {
    flag: "wx",
  });
  console.log("Verified GPUI Windows payload", evidence.sha256);
}
if (import.meta.main) await main();
