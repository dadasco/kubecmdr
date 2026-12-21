import test from "node:test";
import assert from "node:assert/strict";
import {
  mkdtempSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  preview,
  localEnv,
  stageWindows,
  reviewImage,
} from "./bundle-gpui.mjs";

test("GPUI packages contain the native binary and have a separate preview identity", () => {
  const mac = preview("darwin", "arm64");
  const win = preview("win32", "x64");
  assert.equal(mac.destination, "kubecmdr-desktop");
  assert.equal(win.destination, "kubecmdr.exe");
  assert.equal(mac.bundle, "app");
  assert.equal(win.bundle, "nsis");
  assert.equal(win.config.bundle.windows.webviewInstallMode.type, "skip");
  for (const { config } of [mac, win]) {
    assert.equal(config.identifier, "app.kubecmdr.desktop.gpui");
    assert.equal(config.productName, "kubecmdr GPUI");
  }
  assert.throws(() => preview("linux", "x64"));
  assert.throws(() => preview("win32", "arm64"));
});

test("local GPUI packaging excludes release credentials and configuration", () => {
  const env = localEnv({
    KUBECMDR_DESKTOP_OAUTH_JSON: "fixture",
    MACOS_RELEASE_DESKTOP_OAUTH_JSON: "fixture",
    WINDOWS_RELEASE_DESKTOP_OAUTH_JSON: "fixture",
    APPLE_ID: "fixture",
    apple_api_key_path: "fixture",
    TAURI_SIGNING_PRIVATE_KEY: "fixture",
    TAURI_CONFIG: "fixture",
    CARGO_TARGET_DIR: "cache",
    PATH: "bin",
  });
  assert.deepEqual(env, { CARGO_TARGET_DIR: "cache", PATH: "bin" });
});

test("Windows staging checks both payloads and refuses ambiguous installers", (t) => {
  const stage = mkdtempSync(join(tmpdir(), "gpui-preview-"));
  t.after(() => rmSync(stage, { recursive: true, force: true }));
  const release = join(stage, "release");
  const nsis = join(release, "bundle", "nsis");
  mkdirSync(nsis, { recursive: true });
  const exe = join(release, "kubecmdr.exe");
  writeFileSync(exe, "portable fixture");
  assert.throws(() => stageWindows(stage, release, exe), /one NSIS/);
  writeFileSync(join(nsis, "example-setup.exe"), "installer fixture");
  const output = stageWindows(stage, release, exe);
  assert.equal(
    readFileSync(join(output, "portable", "kubecmdr.exe"), "utf8"),
    "portable fixture",
  );
  assert.equal(
    readFileSync(join(output, "installer", "kubecmdr-setup.exe"), "utf8"),
    "installer fixture",
  );
  writeFileSync(join(nsis, "extra.exe"), "extra");
  assert.throws(() => stageWindows(stage, release, exe), /one NSIS/);
});

test(
  "private disk images require the reviewed name, arm64 suffix and sibling stage",
  { skip: process.platform === "win32" },
  () => {
    const app = "/private/stage/release/bundle/macos/kubecmdr.app";
    assert.equal(
      reviewImage(app, "1.2.3"),
      "/private/stage/release/bundle/dmg/kubecmdr_1.2.3_aarch64.dmg",
    );
    assert.throws(() => reviewImage(app, "../image"));
    assert.throws(() => reviewImage(app.replace("kubecmdr", "other"), "1.2.3"));
  },
);
