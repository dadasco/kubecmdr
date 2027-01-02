// The base checkout owns the review data and checker. The candidate supplies
// files, the compiled image and compiler traces, never approvals or code to run.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { join, resolve } from "node:path";
import { parse } from "smol-toml";
import {
  cargoOptions,
  intakeApprovals,
  reviewGraph,
} from "../experiments/gpui-pods/tests/intake.mjs";
import {
  inventory,
  stagePreviewSources,
} from "../experiments/gpui-pods/tests/inventory.mjs";
import {
  appleNotices,
  noticeInputs,
  previewNotices,
} from "../experiments/gpui-pods/tests/notices.mjs";

const policy = (name) =>
  JSON.parse(
    readFileSync(new URL("../policy/" + name + ".json", import.meta.url)),
  );
const proposal = policy("gpui-intake/ci");
const target = "wasm32-unknown-unknown";
const manifest = "experiments/gpui-pods/Cargo.toml";
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");

export function requireCiContext({
  hosted,
  desktop,
  prepare,
  policyPath,
  candidate = process.cwd(),
  ref = process.env.GITHUB_REF_TYPE,
}) {
  const trusted = realpathSync(new URL("../", import.meta.url));
  if (
    !hosted ||
    desktop ||
    prepare ||
    ref === "tag" ||
    realpathSync(candidate) === trusted ||
    realpathSync(policyPath) !== join(trusted, "policy/dependencies.json")
  )
    throw Error("GPUI hosted verification requires an independent CI checkout");
}

export function ciDecision(record = proposal) {
  const { candidate, inputs, graphs, scope } = record;
  if (
    scope !== "hosted-ci-only" ||
    digest(JSON.stringify([candidate, inputs, graphs])) !==
      "640e7264832a93f1920b232ee1a3a23e32a02be8a581b6ea883caa7e71dc31c5"
  )
    throw Error("GPUI hosted CI scope is awaiting separate review");
}

export function verifyInputs(
  root,
  inputs = proposal.inputs,
  env = process.env,
) {
  const base = realpathSync(root);
  const observed = {};
  let changed;
  for (const [name, expected] of Object.entries(inputs)) {
    const file = join(base, name);
    if (realpathSync(file) !== file || !lstatSync(file).isFile())
      throw Error("GPUI CI input changed: " + name);
    observed[name] = digest(readFileSync(file));
    if (observed[name] !== expected) changed ??= name;
  }
  if (changed !== undefined && !browserTransition(base, observed, inputs, env))
    throw Error("GPUI CI input changed: " + changed);
}

// Temporary comparison for the browser builder PR. The trusted base checks
// both policies on AMD64. The laptop uses only the CI proposal.
export function browserTransition(
  root,
  observed,
  inputs = proposal.inputs,
  env = process.env,
) {
  const pr =
    env.GITHUB_ACTIONS === "true" &&
    env.GITHUB_REPOSITORY_ID === "1493706001" &&
    env.GITHUB_EVENT_NAME === "pull_request" &&
    env.GITHUB_REF_TYPE === "branch";
  const laptop =
    env.CI === "true" &&
    !env.GITHUB_ACTIONS &&
    !env.GITHUB_EVENT_NAME &&
    !env.GITHUB_REF_TYPE &&
    inputs === proposal.inputs;
  // SwiftVM runs the independent Linux scan as a private dispatch. Only
  // the CI proposal may use this exception for the builder PR.
  const swift =
    inputs === proposal.inputs &&
    env.CI === "true" &&
    env.GITHUB_ACTIONS === "true" &&
    env.GITHUB_REPOSITORY_ID === "1499430579" &&
    env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
    env.GITHUB_REF_TYPE === "branch" &&
    env.GITHUB_REF === "refs/heads/main" &&
    env.RUNNER_ENVIRONMENT === "self-hosted" &&
    env.RUNNER_OS === "Linux" &&
    env.RUNNER_ARCH === "ARM64" &&
    env.KCM_OS === "linux" &&
    env.KCM_PR === "219" &&
    env.PHASE === "package";
  return (
    (pr || laptop || swift) &&
    realpathSync(root) !== realpathSync(new URL("../", import.meta.url)) &&
    digest(JSON.stringify(inputs)) ===
      "bf22be2f41998dd993accc122f257ee68c9fefd6b0619335f616683ed5fc7b16" &&
    digest(JSON.stringify(observed)) ===
      "ec58a5cb20bd44ded213b8bace1966cac58311b519fd63e423b933a080769a9b"
  );
}

export { matchGpuiUnits as matchBrowserUnits };
export function matchGpuiUnits(graph, units, buildScripts, root = "gpui-pods") {
  const pending = new Set(
    graph
      .trimEnd()
      .split(/\r?\n/)
      .map((line) =>
        line.replace(/ \(\*\)$/, "").replace(/ \(.*\) features=/, " features="),
      ),
  );
  // A build script and its library can have the same Cargo graph entry.
  // Require both artifacts for each feature combination, including host tools.
  const scripts = new Set(
    [...pending].filter((line) =>
      buildScripts.has(line.split(" features=")[0]),
    ),
  );
  const expected = new Set(pending);
  for (const { name, version, features, kind } of units) {
    const key = name + " v" + version + " features=" + features.join(",");
    if (
      !expected.has(key) ||
      !["lib", "proc-macro", "custom-build", "bin"].includes(kind) ||
      (kind === "bin" && name !== root)
    )
      throw Error("Unexpected GPUI compiler unit: " + key);
    if (kind === "custom-build") {
      if (!scripts.delete(key))
        throw Error("Unexpected GPUI build script: " + key);
    } else pending.delete(key);
  }
  if (scripts.size)
    throw Error("Missing GPUI build script: " + [...scripts][0]);
  if (pending.size)
    throw Error("Missing GPUI compiler unit: " + [...pending][0]);
}

export function checkInventory(components) {
  if (!components.length) throw Error("Empty GPUI inventory");
  for (const { purl, properties } of components) {
    const status = properties.find((p) => p.name === "kubecmdr:intake")?.value;
    if (
      !["matching-record", "library-only"].includes(status) &&
      (!["held", "lockfile-only", "identifier-only"].includes(status) ||
        properties.some((p) => p.name === "kubecmdr:" + target))
    )
      throw Error("Unverified GPUI archive or scope: " + purl);
  }
}

// Cargo runs outside the PR checkout. Fetch using the identical trusted
// preview lock. Require a fully populated cache before offline comparisons.
export function browserInventory(dir, out, rootRows, inputs = proposal.inputs) {
  verifyInputs(process.cwd(), inputs);
  const lock = "experiments/gpui-pods/Cargo.lock";
  const source = readFileSync(lock, "utf8");
  if (
    digest(readFileSync(new URL("../" + lock, import.meta.url))) !==
    digest(source)
  )
    throw Error("Trusted GPUI lock differs");
  const packages = parse(source).package;
  const trusted = cargoOptions();
  execFileSync("cargo", ["fetch", "--locked"], trusted);
  const options = { ...trusted, cwd: dir };
  const run = (cmd, ...args) =>
    execFileSync(
      "cargo",
      [
        cmd,
        "--manifest-path",
        resolve(manifest),
        "--locked",
        "--offline",
        "--all-features",
        ...args,
      ],
      options,
    );
  const tree = (edges) =>
    run(
      "tree",
      "--target",
      target,
      "--edges",
      edges,
      "--prefix",
      "none",
      "--format",
      "{p} features={f}",
      "--color",
      "never",
    );
  const full = tree("normal,build");
  const approvals = intakeApprovals();
  const review = reviewGraph(packages, full, approvals);
  for (const field of ["missing", "mismatch", "restricted", "held"])
    if (review[field].length)
      throw Error("GPUI browser " + field + ": " + review[field].join(", "));
  const input = noticeInputs(packages);
  const metadata = JSON.parse(run("metadata", "--format-version=1")).packages;
  const buildScripts = new Set(
    metadata
      .filter((pkg) => pkg.targets.some((t) => t.kind.includes("custom-build")))
      .map((pkg) => pkg.name + " v" + pkg.version),
  );
  const normal = tree("normal,no-proc-macro");
  const bill = inventory({
    ...input,
    metadata,
    graphs: { [target]: { normal, full } },
    approvals,
    verifyManifests: true,
  });
  checkInventory(bill.components);
  const root = new Map(rootRows.map((r) => [r.id, r]));
  const preview = policy("gpui-intake/dependencies");
  const held = policy("gpui-intake/sdk-holds").packages;
  for (const c of bill.components) {
    const shared = root.get(c.purl);
    if (
      shared
        ? shared.integrity !== c.hashes[0].content ||
          shared.license !== c.licenses?.[0].license.name
        : !preview.approvals[c.purl] && !held[c.purl]
    )
      throw Error("Inconsistent GPUI license evidence: " + c.purl);
  }
  const cache = join(
    trusted.env.CARGO_HOME,
    "registry/cache/index.crates.io-1949cf8c6b5b557f",
  );
  stagePreviewSources(bill, cache, out);
  const notices =
    previewNotices({
      ...input,
      policy: preview,
      catalog: policy("gpui-intake/attributions"),
    }) +
    "\n\n" +
    appleNotices(input).report;
  const font = policy("gpui-font");
  const fontPkg = packages.find(
    (p) => "pkg:cargo/" + p.name + "@" + p.version === font.id,
  );
  if (!fontPkg || fontPkg.checksum !== font.integrity)
    throw Error("Wrong GPUI font source");
  const fonts = join(
    trusted.env.CARGO_HOME,
    "registry/src/index.crates.io-1949cf8c6b5b557f",
    fontPkg.name + "-" + fontPkg.version,
    "fonts",
  );
  verifyInputs(fonts, font.files);
  verifyInputs(process.cwd(), {
    [font.asset.path]: font.asset.digest,
  });
  const fontNotices = [
    font.asset.changes,
    ...["Inter-LICENSE", "FiraMono-LICENSE"].map((f) =>
      readFileSync(join(fonts, f), "utf8"),
    ),
  ].join("\n");
  return {
    bill,
    full,
    normal,
    input,
    buildScripts,
    fontNotices,
    notices: notices + "\n" + fontNotices,
  };
}
