// The direct DMG preflight runs before npm installation. Keep this module
// independent of package dependencies and the general distribution scanner.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";

const excluded = ["objc2-exception-helper", "objc2-web-kit"];
const reviewedFiles = {
  "policy/apple-hold.json":
    "0f240f5076536e34a5a2d5a77c516258b06a5162d898f3b51eb1b963a8a45175",
  "policy/gpui-intake/macos-dmg.json":
    "598e754d9c1d7eb6ce75245a7db8f3517c9a06c19d76ac16d5deb2082e6f5c28",
  "experiments/gpui-pods/Cargo.lock":
    "0689dc2d01f946245dfe060668fa0b5444411c3dceed84df6e64f67474b5bceb",
};
const read = (file) =>
  readFileSync(new URL("../" + file, import.meta.url), "utf8");
const nameOf = (id) => id.slice(10).split("@")[0].replaceAll("_", "-");

export function directDmgScope(load = read) {
  const files = {};
  for (const [file, pin] of Object.entries(reviewedFiles)) {
    const text = load(file).replaceAll("\r\n", "\n");
    if (createHash("sha256").update(text).digest("hex") !== pin)
      throw Error("Recheck Apple distribution scope for " + file);
    files[file] = text;
  }
  const holds = JSON.parse(files["policy/apple-hold.json"]);
  const policy = JSON.parse(files["policy/gpui-intake/macos-dmg.json"]);
  const libraries = [],
    absent = [];
  for (const [id, hold] of Object.entries(holds)) {
    const grant = policy.approvals[id];
    if (excluded.includes(nameOf(id)) && !grant) {
      absent.push(id);
    } else if (
      grant?.scope === "dmg-apple-library" &&
      grant.integrity === hold.integrity &&
      grant.license === hold.license &&
      grant.selected === "MIT" &&
      grant.units.includes("lib")
    ) {
      libraries.push(id);
    } else throw Error("No direct DMG decision for " + id);
  }
  if (
    libraries.length !== 8 ||
    absent.length !== 2 ||
    policy.channel !== "direct-dmg" ||
    policy.target !== "aarch64-apple-darwin"
  )
    throw Error("Incomplete direct DMG Apple decisions");
  // Five other exact versions share names with the ten legacy holds.
  const heldNames = new Set(libraries.map(nameOf));
  const additionalLibraries = [],
    identifiers = [];
  for (const [id, grant] of Object.entries(policy.approvals)) {
    if (!heldNames.has(nameOf(id)) || holds[id]) continue;
    if (grant.scope === "dmg-apple-library") additionalLibraries.push(id);
    else if (grant.scope === "dmg-identifier-only") identifiers.push(id);
    else throw Error("Unexpected Apple DMG scope " + id);
  }
  return { libraries, absent, additionalLibraries, identifiers };
}

// The two legacy dependencies must not enter even as alternate versions or
// build-only metadata. Reconcile all sources before delivering the evidence.
export function checkDmgHoldEvidence(
  { lock, active, runtime, units, observed },
  verifiedApple,
  embedded,
) {
  const scope = directDmgScope();
  const held = new Set([...scope.libraries, ...scope.absent].map(nameOf));
  const allowed = new Set([...scope.libraries, ...scope.additionalLibraries]);
  const withIdentifiers = new Set([...allowed, ...scope.identifiers]);
  const compiled = new Set(units.map((u) => u.id));
  for (const [source, expected] of [
    [lock.keys(), withIdentifiers],
    [active.keys(), allowed],
    [runtime, allowed],
    [compiled, allowed],
    [observed, withIdentifiers],
    [
      embedded.map((p) => "pkg:cargo/" + p.name + "@" + p.version),
      withIdentifiers,
    ],
    [verifiedApple, allowed],
  ]) {
    const seen = new Set();
    for (const id of source) {
      if (typeof id !== "string" || !id.startsWith("pkg:cargo/"))
        throw Error("Invalid DMG package identity");
      if (!held.has(nameOf(id))) continue;
      if (!expected.has(id)) throw Error("Unapproved Apple occurrence " + id);
      seen.add(id);
    }
    if (seen.size !== expected.size)
      throw Error("Missing required Apple DMG occurrence");
  }
  return scope;
}

function commit(ref) {
  return execFileSync("git", ["rev-parse", "--verify", ref + "^{commit}"], {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();
}
export function requireDmgCheckout(env = process.env, resolve = commit) {
  const version = JSON.parse(read("package.json")).version;
  const tag =
    env.GITHUB_EVENT_NAME === "push" &&
    env.GITHUB_REF === "refs/tags/v" + version;
  const main =
    env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
    env.GITHUB_REF === "refs/heads/main";
  const sha = env.GITHUB_SHA;
  if (
    env.GITHUB_ACTIONS !== "true" ||
    env.GITHUB_REPOSITORY !== "dadasco/kubecmdr" ||
    env.GITHUB_REPOSITORY_ID !== "1493706001" ||
    env.GITHUB_REPOSITORY_OWNER_ID !== "206176390" ||
    env.GITHUB_REF_PROTECTED !== "true" ||
    !/^\d+\.\d+\.\d+$/.test(version) ||
    !/^[0-9a-f]{40}$/.test(sha) ||
    !(main || tag) ||
    resolve("HEAD") !== sha ||
    resolve("refs/remotes/origin/main") !== sha ||
    (tag && resolve(env.GITHUB_REF) !== sha)
  )
    throw Error("Require protected main or its matching release tag");
  directDmgScope();
}

// Called workflows can be disabled independently of their caller. Do not
// schedule the Mac job if its state cannot be confirmed.
function workflowState() {
  return execFileSync(
    "gh",
    [
      "api",
      "--hostname",
      "github.com",
      "--method",
      "GET",
      "repos/dadasco/kubecmdr/actions/workflows/macos-dmg.yml",
      "--jq",
      ".state",
    ],
    { encoding: "utf8", timeout: 30000, stdio: ["ignore", "pipe", "pipe"] },
  ).trim();
}
export function reportDmgEligibility(check, state, output, summary) {
  let eligible = false;
  try {
    check();
    eligible = state() === "active";
  } catch {
    // Fail closed without exposing subprocess diagnostics in the run summary.
  }
  output("macos=" + eligible + "\n");
  if (!eligible)
    summary(
      "macOS distribution blocked. Check the protected revision, Apple decisions and DMG workflow status.\n",
    );
}
if (import.meta.main) {
  if (process.argv.length === 3 && process.argv[2] === "--report") {
    reportDmgEligibility(
      requireDmgCheckout,
      workflowState,
      (line) => appendFileSync(process.env.GITHUB_OUTPUT, line),
      (line) => appendFileSync(process.env.GITHUB_STEP_SUMMARY, line),
    );
  } else {
    if (process.argv.length !== 2) throw Error("Unexpected DMG gate arguments");
    try {
      requireDmgCheckout();
    } catch {
      console.error(
        "macOS distribution blocked. Verify the protected release checkout and direct DMG decisions.",
      );
      process.exitCode = 1;
    }
  }
}
