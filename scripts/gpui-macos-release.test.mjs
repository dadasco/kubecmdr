import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  checkedMacImage,
  stageMacDelivery,
  requireMacRelease,
  buildMacCandidate,
  readCandidate,
  candidatePaths,
} from "./gpui-macos-release.mjs";
import {
  readdirSync,
  readFileSync,
  mkdtempSync,
  writeFileSync,
  mkdirSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createHash } from "node:crypto";
const revision = "a".repeat(40);
const env = {
  GITHUB_SHA: revision,
  GITHUB_ACTIONS: "true",
  RUNNER_OS: "macOS",
  RUNNER_ARCH: "ARM64",
  GITHUB_EVENT_NAME: "push",
  GITHUB_REF: "refs/tags/v1.2.3",
};
test("Mac build binds exact protected refs to the host, version and checkout", () => {
  const check = (patch) =>
    requireMacRelease({ ...env, ...patch }, revision, "1.2.3");
  check({});
  check({
    GITHUB_EVENT_NAME: "workflow_dispatch",
    GITHUB_REF: "refs/heads/main",
  });
  for (const patch of [
    { GITHUB_EVENT_NAME: "pull_request" },
    { GITHUB_EVENT_NAME: "workflow_dispatch" },
    { GITHUB_REF: "refs/heads/main" },
    { GITHUB_REF: "refs/tags/v1.2.4" },
    { RUNNER_OS: "Linux" },
    { RUNNER_ARCH: "X64" },
    { GITHUB_SHA: "b".repeat(40) },
    { GITHUB_ACTIONS: "false" },
  ])
    assert.throws(() => check(patch));
});
test("Mac release stages stop outside a protected release without disclosing configuration", () => {
  for (const stage of ["build", "check", "verify"]) {
    const result = spawnSync(
      process.execPath,
      ["scripts/gpui-macos-release.mjs", stage],
      {
        encoding: "utf8",
        env: {
          ...process.env,
          GITHUB_ACTIONS: "false",
          KUBECMDR_DESKTOP_OAUTH_JSON: "sentinel",
        },
      },
    );
    assert.equal(result.status, 1);
    assert.match(result.stderr, /macOS distribution blocked/);
    assert.doesNotMatch(result.stdout + result.stderr, /sentinel/);
  }
});
test("Mac replay rejects invalid credentials, stale candidate hashes, commits and traces", async (t) => {
  const base = mkdtempSync(join(tmpdir(), "mac-stage-"));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  await assert.rejects(
    buildMacCandidate(base, revision, "sentinel"),
    /Invalid Desktop/,
  );
  const { work, trace, proof } = candidatePaths(base);
  mkdirSync(work, { recursive: true });
  const record = JSON.stringify({ revision, traceSHA256: "0".repeat(64) });
  writeFileSync(proof, record);
  writeFileSync(trace, "other");
  const pin = createHash("sha256").update(record).digest("hex");
  assert.throws(
    () => readCandidate(base, revision, "0".repeat(64)),
    /candidate evidence/,
  );
  assert.throws(() => readCandidate(base, "b".repeat(40), pin), /revision/);
  assert.throws(() => readCandidate(base, revision, pin), /trace/);
});

test("Developer ID and notary stages reject the hold before using credentials", () => {
  for (const script of ["sign-gpui-dmg", "notarize-gpui-dmg"]) {
    const result = spawnSync("bash", ["scripts/" + script + ".sh"], {
      encoding: "utf8",
      env: {
        ...process.env,
        GITHUB_ACTIONS: "false",
        MACOS_CERTIFICATE_BASE64: "sentinel",
        MACOS_CERTIFICATE_PASSWORD: "sentinel",
        MACOS_NOTARY_KEY_BASE64: "sentinel",
      },
    });
    assert.equal(result.status, 1);
    assert.match(result.stderr, /macOS distribution blocked/);
    assert.doesNotMatch(result.stdout + result.stderr, /sentinel/);
  }
});
test("Mac signing stages require candidate verification, timestamp, hardened runtime, accepted ticket and Gatekeeper", () => {
  const script = (name) => readFileSync("scripts/" + name + ".sh", "utf8");
  const sign = script("sign-gpui-dmg"),
    notary = script("notarize-gpui-dmg"),
    verify = script("verify-gpui-signature");
  assert.match(
    sign,
    /unset MACOS_CERTIFICATE_BASE64 MACOS_CERTIFICATE_PASSWORD[\s\S]*release\.mjs check[\s\S]*security import[\s\S]*--timestamp[\s\S]*--options runtime[\s\S]*hdiutil create[\s\S]*verify-gpui-signature\.sh signed/,
  );
  assert.match(sign, /trap cleanup EXIT/);
  assert.match(sign, /security delete-keychain/);
  assert.match(
    notary,
    /unset MACOS_NOTARY_KEY_BASE64[\s\S]*verify-gpui-signature\.sh signed[\s\S]*MACOS_SIGNED_SHA256[\s\S]*notarytool submit[\s\S]*--wait[\s\S]*== Accepted[\s\S]*stapler staple[\s\S]*verify-gpui-signature\.sh notarized/,
  );
  assert.match(verify, /anchor apple generic.*subject\.OU.*MACOS_TEAM_ID/);
  assert.match(
    verify,
    /stapler validate[\s\S]*spctl --assess --type open[\s\S]*spctl --assess --type execute/,
  );
});

test("the notarized image pin follows the exact DMG bytes", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "mac-image-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "kubecmdr.dmg");
  writeFileSync(file, "fixture");
  const pin = createHash("sha256").update("fixture").digest("hex");
  assert.deepEqual(checkedMacImage(file, pin), {
    image: "kubecmdr.dmg",
    sha256: pin,
  });
  writeFileSync(file, "replacement");
  assert.throws(() => checkedMacImage(file, pin));
});
test("Mac delivery excludes traces, private paths, scanner binaries and review notes", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "mac-delivery-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const app = join(dir, "kubecmdr.app"),
    out = join(dir, "out");
  const scan = {
    metadata: { component: { name: app } },
    components: [
      { type: "file", name: app + "/Contents/MacOS/kubecmdr-desktop" },
    ],
  };
  const write = (file, data) => writeFileSync(join(dir, file), data);
  write("app.cdx.json", JSON.stringify(scan));
  for (const name of ["cargo.jsonl", "syft", "grype", "candidate.json"])
    write(name, "sentinel");
  for (const name of ["dependencies.cdx.json", "advisories.json"])
    write(name, "{}");
  const digest = (s) => createHash("sha256").update(s).digest("hex");
  write("THIRD-PARTY-NOTICES.txt", "notice");
  mkdirSync(join(dir, "MPL-SOURCES"));
  const names = ["option-ext-0.2.0.crate", "cbindgen-0.28.0.crate"];
  for (const name of [...names, "README.txt", "LICENSE.txt", "private"])
    write("MPL-SOURCES/" + name, name);
  write(
    "MPL-SOURCES/SHA256SUMS",
    names.map((n) => digest(n) + "  " + n + "\n").join(""),
  );
  const review = {
    noticesSHA256: digest("notice"),
    programSHA256: digest("program"),
    checks: { appleHold: { libraries: [], absent: [] } },
    payload: { hashes: {} },
    report: { internal: "sentinel", target: "aarch64-apple-darwin", units: [] },
  };
  const stage = () => stageMacDelivery({ dir, out, app, revision, review });
  assert.throws(
    () =>
      stageMacDelivery({
        dir,
        out,
        app,
        revision,
        review: { ...review, programSHA256: undefined },
      }),
    /program comparison/,
  );
  stage();
  assert.deepEqual(readdirSync(out).sort(), [
    "MPL-SOURCES",
    "THIRD-PARTY-NOTICES.txt",
    "advisories.json",
    "dependencies.cdx.json",
    "desktop-compiler.json",
    "desktop.cdx.json",
    "report.json",
  ]);
  assert.equal(readdirSync(join(out, "MPL-SOURCES")).length, 5);
  for (const name of readdirSync(out).filter((n) => n.endsWith(".json"))) {
    const data = readFileSync(join(out, name), "utf8");
    assert.ok(!data.includes("sentinel") && !data.includes(dir));
  }
  assert.throws(stage);
  write("THIRD-PARTY-NOTICES.txt", "new");
  assert.throws(stage, /Changed Mac notices/);
});
