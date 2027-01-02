// Direct download of the Linux image with its embedded GPUI browser only.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { readFileSync, realpathSync, existsSync } from "node:fs";
import { resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { activePackages } from "../experiments/gpui-pods/tests/intake.mjs";
import { compiledNotices } from "../experiments/gpui-pods/tests/notices.mjs";
import { fullGraphUnits, verifyHostedRestrictions } from "./restrictions.mjs";
import { matchGpuiUnits } from "./gpui-ci.mjs";

const load = (name) =>
  JSON.parse(
    readFileSync(
      new URL("../policy/gpui-intake/" + name + ".json", import.meta.url),
    ),
  );
const policy = load("hosted");
const intake = load("dependencies").approvals;
const wasmTarget = "wasm32-unknown-unknown";
const sha = (body) => createHash("sha256").update(body).digest("hex");

export function checkHostedPolicy(record = policy) {
  if (
    sha(JSON.stringify(record)) !==
    "92864e1cd6fa6d5b70672706c32f23a20ec545c166d099872083443d84b87af9"
  )
    throw Error("Unreviewed hosted distribution decision");
  return record;
}

export function checkBrowserTerms(compiled, active, runtime) {
  const pending = new Set(Object.keys(policy.approvals)),
    seen = new Set();
  for (const { id, license, integrity, body } of compiled) {
    if (
      seen.has(id) ||
      !active.has(id) ||
      active.get(id) !== integrity ||
      !body?.trim()
    )
      throw Error("Invalid browser notice " + id);
    seen.add(id);
    // compiledNotices independently checks all shared root decisions.
    if (!intake[id]) continue;
    const { role, noticeBlockSHA256, ...record } = policy.approvals[id] ?? {};
    if (
      !pending.delete(id) ||
      !isDeepStrictEqual(record, intake[id]) ||
      (record.scope && record.scope !== "gpui-library") ||
      record.integrity !== integrity ||
      record.license !== license ||
      !policy.allowed.includes(license) ||
      role !== (runtime.has(id) ? "runtime" : "build") ||
      sha(body) !== noticeBlockSHA256
    )
      throw Error("Unreviewed browser scope or credit " + id);
  }
  if (pending.size || seen.size !== active.size)
    throw Error("Incomplete browser decisions or credits");
}

export function browserRelease({ input, full, normal, bill, fontNotices }) {
  const active = activePackages(input.packages, full);
  const runtime = activePackages(input.packages, normal);
  const { compiled } = compiledNotices(input, active);
  checkBrowserTerms(compiled, active, runtime);
  const components = bill.components.filter((c) => active.has(c.purl));
  if (components.length !== active.size) throw Error("Incomplete browser SBOM");
  return {
    bill: { ...bill, components },
    notices: [...compiled.map((row) => row.body), fontNotices].join("\n\n"),
  };
}

export function hostedCompilerGraph(units) {
  return [
    ...new Set(
      units.map(
        ({ name, version, features }) =>
          name + " v" + version + " features=" + [...features].sort().join(","),
      ),
    ),
  ].sort();
}

export function checkHostedGraph(target, units, native = false) {
  const pins = native ? policy.nativeGraphs : policy.fullGraphs;
  if (sha([...units].sort().join("\n")) !== pins[target])
    throw Error(
      "Unreviewed hosted " +
        (native ? "compiler" : "build") +
        " graph for " +
        target,
    );
}

export function hostedRestrictions(rows, approvals, dir, builds) {
  const [server, wasm] = builds;
  if (
    builds.length !== 2 ||
    !Object.hasOwn(policy.nativeGraphs, server.target) ||
    wasm.target !== wasmTarget
  )
    throw Error("Require Linux and browser compiler evidence");
  const graphs = verifyHostedRestrictions(
    rows,
    approvals,
    dir,
    builds,
    policy.graphs,
  );
  for (const target of Object.keys(policy.fullGraphs))
    checkHostedGraph(target, fullGraphUnits(dir, target));
  checkHostedGraph(wasmTarget, hostedCompilerGraph(wasm.units));
  // Cargo resolves proc-macro dependencies for the build host. The server
  // compiles inside Alpine, while the independent scanner runs on macOS or GNU.
  const native = hostedCompilerGraph(server.units);
  checkHostedGraph(server.target, native, true);
  const { packages } = JSON.parse(
    execFileSync(
      "cargo",
      [
        "metadata",
        "--manifest-path",
        resolve("Cargo.toml"),
        "--offline",
        "--locked",
        "--format-version=1",
        "--filter-platform",
        server.target,
      ],
      { cwd: dir, maxBuffer: 64 * 1024 * 1024 },
    ),
  );
  const scripts = new Set(
    packages
      .filter((p) => p.targets.some((t) => t.kind.includes("custom-build")))
      .map((p) => p.name + " v" + p.version),
  );
  matchGpuiUnits(native.join("\n"), server.units, scripts, "kubecmdr-server");
  return graphs;
}

// Private preparation and the protected tag check are distinct from PR scans.
export function releaseRevision({
  prepare,
  same,
  trusted,
  candidate,
  clean,
  env,
}) {
  if (!clean || !/^[a-f0-9]{40}$/.test(trusted) || trusted !== candidate)
    throw Error("Require clean matching hosted release checkouts");
  if (prepare) {
    if (!same || env.GITHUB_ACTIONS || env.GITHUB_REF_TYPE === "tag")
      throw Error("Hosted preparation requires a local trusted checkout");
  } else if (
    same ||
    env.GITHUB_ACTIONS !== "true" ||
    !["push", "workflow_dispatch"].includes(env.GITHUB_EVENT_NAME) ||
    env.GITHUB_REPOSITORY !== "dadasco/kubecmdr" ||
    env.GITHUB_REPOSITORY_ID !== "1493706001" ||
    env.GITHUB_REPOSITORY_OWNER_ID !== "206176390" ||
    env.GITHUB_REF_TYPE !== "tag" ||
    env.GITHUB_REF_PROTECTED !== "true" ||
    !/^refs\/tags\/v\d+\.\d+\.\d+$/.test(env.GITHUB_REF) ||
    env.GITHUB_WORKFLOW_REF !==
      "dadasco/kubecmdr/.github/workflows/versioned.yml@" + env.GITHUB_REF ||
    [env.GITHUB_SHA, env.GITHUB_WORKFLOW_SHA, env.TRUSTED_SHA].some(
      (sha) => sha !== trusted,
    )
  )
    throw Error("Hosted tag scan requires the protected versioned build");
  return trusted;
}

export function distributionContext({
  prepare,
  policyPath,
  out,
  desktop,
  finished = false,
}) {
  const trusted = realpathSync(new URL("../", import.meta.url));
  const candidate = realpathSync(process.cwd());
  if (
    desktop ||
    (!finished && existsSync(out)) ||
    realpathSync(policyPath) !== resolve(trusted, "policy/dependencies.json")
  )
    throw Error("Require fresh hosted output and trusted policy");
  const git = (cwd, ...args) =>
    execFileSync("git", args, { cwd, encoding: "utf8" }).trim();
  const revision = releaseRevision({
    prepare,
    same: trusted === candidate,
    trusted: git(trusted, "rev-parse", "HEAD"),
    candidate: git(candidate, "rev-parse", "HEAD"),
    clean: [...new Set([trusted, candidate])].every(
      (dir) => !git(dir, "status", "--porcelain", "--untracked-files=normal"),
    ),
    env: process.env,
  });
  return { revision, ...checkHostedPolicy() };
}
