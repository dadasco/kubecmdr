import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { gpuiFeatures } from "./compiler.mjs";
import {
  windowsContext,
  compilerRecord,
  bundleArgs,
  verifyCandidate,
} from "./gpui-windows.mjs";
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const revision = "a".repeat(40);
const env = {
  GITHUB_SHA: revision,
  GITHUB_ACTIONS: "true",
  RUNNER_OS: "Windows",
  RUNNER_ARCH: "X64",
  GITHUB_REPOSITORY: "dadasco/kubecmdr",
  GITHUB_EVENT_NAME: "workflow_dispatch",
  GITHUB_REF: "refs/heads/main",
  GITHUB_REF_TYPE: "branch",
  ARTIFACT_KIND: "unsigned",
};
const tag = {
  ...env,
  GITHUB_EVENT_NAME: "push",
  GITHUB_REF: "refs/tags/v1.0.0",
  GITHUB_REF_TYPE: "tag",
  ARTIFACT_KIND: "signed",
};
const pr = {
  ...env,
  GITHUB_EVENT_NAME: "pull_request",
  GITHUB_REF: "refs/pull/42/merge",
};
test("only a matching protected release build can consume a Desktop client", () => {
  const check = (e, client) => windowsContext(e, revision, "1.0.0", client);
  const oauth = JSON.stringify({
    installed: { client_id: "sample", client_secret: "example" },
  });
  for (const e of [pr, env, { ...env, ARTIFACT_KIND: "self-signed" }]) {
    check(e);
    assert.throws(() => check(e, oauth));
    assert.throws(() => check({ ...e, ARTIFACT_KIND: "signed" }, oauth));
  }
  check(tag, oauth);
  check({ ...tag, GITHUB_EVENT_NAME: "workflow_dispatch" }, oauth);
  for (const key of Object.keys(tag))
    assert.throws(() => check({ ...tag, [key]: "wrong" }, oauth));
  for (const client of [undefined, "{}", '{"installed":{}}'])
    assert.throws(() => check(tag, client));
  assert.throws(() => check({ ...pr, ARTIFACT_KIND: "self-signed" }));
  assert.throws(() => check({ ...env, GITHUB_REF: "refs/tags/v1.0.0" }));
});

test("bundle the external program with NSIS without binary patching or WebView2", () => {
  const command = { cmd: "C:\\SDK Tools\\signtool.exe", args: ["sign", "%1"] };
  for (const signer of [undefined, command]) {
    const args = bundleArgs(signer);
    assert.equal(args[0], "bundle");
    assert.ok(args.includes("--ci") && args.includes("--no-binary-patching"));
    assert.deepEqual(args.slice(-2), ["--bundles", "nsis"]);
    const config = JSON.parse(args[args.indexOf("--config") + 1]);
    assert.deepEqual(config, {
      bundle: {
        windows: {
          webviewInstallMode: { type: "skip" },
          ...(signer && { signCommand: signer }),
        },
      },
    });
  }
});

function fixture() {
  const bytes = Buffer.alloc(512);
  bytes.write("MZ");
  bytes.writeUInt32LE(128, 60);
  bytes.writeUInt32LE(0x4550, 128);
  bytes.writeUInt16LE(0x8664, 132);
  bytes.writeUInt16LE(0x20b, 152);
  const unit = (name, features = []) => ({
    id: "pkg:cargo/" + name + "@0.3.0",
    features,
    kind: "lib",
  });
  const report = {
    target: "x86_64-pc-windows-msvc",
    lockSHA256: sha(readFileSync("experiments/gpui-pods/Cargo.lock")),
    binarySHA256: sha(bytes),
    units: [
      unit("gpui", [
        "default",
        "font-kit",
        "wayland",
        "windows-manifest",
        "x11",
      ]),
      unit("gpui_platform_windows"),
    ],
  };
  const localUnits = [
    { id: "pkg:cargo/gpui-pods@0.1.0", kind: "bin", features: gpuiFeatures },
    unit("kubecmdr-model"),
    unit("kubecmdr-engine"),
    unit("kubecmdr-core"),
  ];
  return { bytes, build: { report, localUnits, blocked: false } };
}
test("bind a complete auditable Cargo build to the revision and the entire staged executable", () => {
  const { bytes, build } = fixture();
  const changed = Buffer.from(bytes);
  changed[500] = 42;
  const record = compilerRecord(build, bytes, revision, "unsigned");
  const raw = Buffer.from(JSON.stringify(record));
  const check = (patch = {}) =>
    verifyCandidate({
      raw,
      expected: sha(raw),
      revision,
      kind: "unsigned",
      compiled: bytes,
      portable: bytes,
      ...patch,
    });
  const evidence = check();
  assert.equal(evidence.kind, "windows-gpui");
  assert.equal(evidence.sha256, sha(bytes));
  assert.equal(evidence.units[0].name, "gpui");
  for (const patch of [
    { expected: undefined },
    { revision: "0".repeat(40) },
    { kind: "signed" },
    { raw: Buffer.from("{}") },
    { compiled: changed },
    { portable: changed },
  ])
    assert.throws(() => check(patch));
  assert.throws(() =>
    compilerRecord({ ...build, blocked: true }, bytes, revision, "unsigned"),
  );
  assert.throws(() => compilerRecord(build, changed, revision, "unsigned"));
  assert.throws(() =>
    compilerRecord({ ...build, localUnits: [] }, bytes, revision, "unsigned"),
  );
});

test("the portable executable advertises the reviewed product and release version", () => {
  const rc = readFileSync("experiments/gpui-pods/assets/desktop.rc", "utf8");
  const { name, version } = JSON.parse(readFileSync("package.json"));
  assert.ok(rc.includes('#define KUBECMDR_PRODUCT_VERSION "' + version + '"'));
  assert.ok(
    rc.includes(
      "#define KUBECMDR_FILE_VERSION " +
        version.split(/[-+]/)[0].replaceAll(".", ",") +
        ",0",
    ),
  );
  assert.ok(rc.includes('VALUE "ProductName", "' + name + '"'));
  assert.ok(rc.includes('VALUE "ProductVersion", KUBECMDR_PRODUCT_VERSION'));
  assert.ok(rc.includes('VALUE "FileVersion", KUBECMDR_PRODUCT_VERSION'));
});
