// Local previews only. Build the GPUI binary with Cargo, then use the existing
// desktop bundler in a fresh staging directory, separate from release artifacts.
import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { basename, join, resolve } from "node:path";
import { createHash } from "node:crypto";
import { desktopPayload } from "./restrictions.mjs";
import { buildDesktop, profile } from "./build-gpui.mjs";

export function preview(os, arch) {
  const config = {
    productName: "kubecmdr GPUI",
    identifier: "app.kubecmdr.desktop.gpui",
  };
  if (os === "darwin" && arch === "arm64")
    return { bundle: "app", destination: "kubecmdr-desktop", config };
  if (os === "win32" && arch === "x64")
    return {
      bundle: "nsis",
      destination: "kubecmdr.exe",
      config: {
        ...config,
        bundle: { windows: { webviewInstallMode: { type: "skip" } } },
      },
    };
  throw Error("Build on Apple Silicon or Windows x64.");
}

export function localEnv(env) {
  return Object.fromEntries(
    Object.entries(env).filter(
      ([key]) =>
        !/^(?:(?:KUBECMDR|MACOS_RELEASE|WINDOWS_RELEASE)_DESKTOP_OAUTH_JSON$|APPLE_|TAURI_)/i.test(
          key,
        ),
    ),
  );
}

export function stageWindows(stage, release, exe) {
  const payload = join(stage, "preview");
  const nsis = join(release, "bundle", "nsis");
  const installers = readdirSync(nsis).filter((f) => f.endsWith(".exe"));
  if (installers.length !== 1) throw Error("Expected one NSIS setup program");
  for (const [file, folder, name] of [
    [exe, "portable", "kubecmdr.exe"],
    [join(nsis, installers[0]), "installer", "kubecmdr-setup.exe"],
  ]) {
    const dir = join(payload, folder);
    mkdirSync(dir, { recursive: true });
    const dest = join(dir, name);
    copyFileSync(file, dest);
    const digest = createHash("sha256")
      .update(readFileSync(dest))
      .digest("hex");
    writeFileSync(dest + ".sha256", digest + "  " + name + "\n");
  }
  desktopPayload(payload, "x86_64-pc-windows-msvc");
  return payload;
}

function bundlePreview(args) {
  const { bundle } = preview(process.platform, process.arch);
  const root = resolve(import.meta.dirname, "..");
  const lab = join(root, "experiments", "gpui-pods");
  // Windows process.env preserves case-insensitive lookup for PowerShell overrides.
  const { features } = profile(["desktop", ...args], process.env);
  const env = localEnv(process.env);
  const run = (tool, args, cwd = root) =>
    execFileSync(tool, args, { cwd, env, stdio: "inherit" });
  console.log("GPUI desktop features: " + features);
  const binary = buildDesktop(features, env);
  const windows = bundle === "nsis";
  if (windows)
    run(
      "cargo",
      [
        "test",
        "--release",
        "--locked",
        "--features",
        features,
        "--test",
        "windows_desktop",
      ],
      lab,
    );
  return stagePreview(binary, env);
}
export function stagePreview(
  binary,
  input,
  { dmg = false, product = false } = {},
) {
  const { bundle, destination, config } = preview(
    process.platform,
    process.arch,
  );
  const windows = bundle === "nsis";
  const root = resolve(import.meta.dirname, "..");
  const env = localEnv(input);
  if (dmg || product) {
    if (windows) throw Error("Review DMGs require Apple Silicon");
    env.CI = "true";
  }
  const run = (tool, args) =>
    execFileSync(tool, args, { cwd: root, env, stdio: "inherit" });
  const target = join(root, "target");
  mkdirSync(target, { recursive: true });
  const stage = mkdtempSync(join(target, "gpui-preview-"));
  const release = join(stage, "release");
  mkdirSync(release);
  const exe = join(release, destination);
  copyFileSync(binary, exe);
  env.CARGO_TARGET_DIR = stage;
  // GPUI has no Tauri bundle-type marker to rewrite.
  run(process.execPath, [
    "node_modules/@tauri-apps/cli/tauri.js",
    "bundle",
    "--ci",
    "--no-binary-patching",
    "--config",
    JSON.stringify(
      dmg || product ? { bundle: { macOS: { signingIdentity: "-" } } } : config,
    ),
    "--bundles",
    dmg ? "app,dmg" : bundle,
  ]);
  if (windows) return stageWindows(stage, release, exe);

  const app = join(
    release,
    "bundle",
    "macos",
    dmg || product ? "kubecmdr.app" : config.productName + ".app",
  );
  run("codesign", ["--verify", "--deep", "--strict", app]);
  run("lipo", [
    join(app, "Contents", "MacOS", destination),
    "-verify_arch",
    "arm64",
  ]);
  desktopPayload(app, "aarch64-apple-darwin");
  return app;
}

if (import.meta.main)
  console.log("Local GPUI preview", bundlePreview(process.argv.slice(2)));

export function reviewImage(app, version) {
  if (
    !/^\d+\.\d+\.\d+$/.test(version) ||
    !app.endsWith("/bundle/macos/kubecmdr.app")
  )
    throw Error("Unexpected private DMG input");
  return resolve(app, "../../dmg/kubecmdr_" + version + "_aarch64.dmg");
}

export function verifyReviewImage(app, input) {
  const root = resolve(import.meta.dirname, "..");
  const version = JSON.parse(readFileSync(join(root, "package.json"))).version;
  const image = reviewImage(app, version);
  const digest = () =>
    createHash("sha256").update(readFileSync(image)).digest("hex");
  const sha256 = digest();
  writeFileSync(image + ".sha256", sha256 + "  " + basename(image) + "\n", {
    flag: "wx",
  });
  execFileSync("bash", ["scripts/verify-dmg.sh", image, "--private-review"], {
    cwd: root,
    env: localEnv(input),
    stdio: "inherit",
  });
  if (sha256 !== digest())
    throw Error("Disk image changed during verification");
  return { image, sha256 };
}
