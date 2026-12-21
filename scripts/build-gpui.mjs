import {
  captureWasm,
  checkLibraryBuild,
  checkInventoryEdges,
} from "./compiler.mjs";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";

const options = {
  GPUI_YAML_EDITS: "yaml-edits",
  GPUI_WORKLOAD_ACTIONS: "workload-actions",
  GPUI_POD_SHELLS: "pod-shells",
  GPUI_PORT_FORWARDS: "port-forwards",
  GPUI_POD_FILES: "pod-files",
  GPUI_VOLUME_BROWSER: "volume-browser",
};

export function profile(args, env) {
  let target;
  let full = false;
  for (const arg of args) {
    if (arg === "--full" && !full) full = true;
    else if (
      !target &&
      ["both", "desktop", "web", "--print-features"].includes(arg)
    )
      target = arg;
    else
      throw Error(
        "Usage: npm run build:gpui -- [desktop|web|both|--print-features] [--full]",
      );
  }
  const features = ["live"];
  for (const [key, name] of Object.entries(options)) {
    const value = env[key] ?? (full ? "1" : "0");
    if (value === "1") features.push(name);
    else if (value !== "0") throw Error("Expected 0 or 1 for " + key);
  }
  return { target: target ?? "both", features: features.join(",") };
}

// CI installs the pinned tool before GITHUB_PATH reaches the next step.
export function bindgenCli(platform = process.platform, exists = existsSync) {
  const local = resolve(
    import.meta.dirname,
    "../target/tools/bin",
    platform === "win32" ? "wasm-bindgen.exe" : "wasm-bindgen",
  );
  return exists(local) ? local : "wasm-bindgen";
}

export function webInputs(packages, cli) {
  const fonts = packages.find(
    (p) => p.name === "cosmic-text" && p.version === "0.19.0",
  );
  if (!fonts)
    throw Error("Expected the pinned cosmic-text 0.19.0 font package");
  const bindgen = packages.find((p) => p.name === "wasm-bindgen");
  if (!bindgen || cli !== "wasm-bindgen " + bindgen.version)
    throw Error(
      "Install wasm-bindgen-cli matching Cargo.lock (" + bindgen?.version + ")",
    );
  return { fonts: join(dirname(fonts.manifest_path), "fonts") };
}

export function desktopArtifact(log) {
  const found = [];
  for (const line of log.trim().split(/\r?\n/)) {
    const message = JSON.parse(line);
    if (
      message.reason === "compiler-artifact" &&
      message.target.name === "kubecmdr-gpui" &&
      message.target.kind.includes("bin") &&
      message.executable
    )
      found.push(message.executable);
  }
  if (found.length !== 1)
    throw Error("Expected one GPUI desktop executable from Cargo");
  return found[0];
}

export function binaryArgs(features) {
  return [
    "build",
    "--release",
    "--locked",
    "--features",
    features,
    "--bin",
    "kubecmdr-gpui",
  ];
}

function preflight(features, env, target) {
  const args = [
    "tree",
    "--locked",
    "--features",
    features,
    "--edges",
    "normal,build",
    "--prefix",
    "none",
    "--format",
    "{p} features={f}",
  ];
  if (target) args.push("--target", target);
  checkInventoryEdges(
    execFileSync("cargo", args, {
      cwd: resolve(import.meta.dirname, "../experiments/gpui-pods"),
      encoding: "utf8",
      env,
    }),
  );
}

export function buildDesktop(features, env) {
  preflight(features, env);
  const log = execFileSync(
    "cargo",
    [...binaryArgs(features), "--message-format=json-render-diagnostics"],
    {
      cwd: resolve(import.meta.dirname, "../experiments/gpui-pods"),
      env,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "inherit"],
      maxBuffer: 128 * 1024 * 1024,
    },
  );
  checkLibraryBuild(log);
  return desktopArtifact(log);
}

function build({ target, features }) {
  if (target === "--print-features") return console.log(features);
  console.log("GPUI " + target + " features: " + features);
  const cwd = resolve(import.meta.dirname, "../experiments/gpui-pods");
  const run = (tool, args, env = process.env) =>
    execFileSync(tool, args, { cwd, env, stdio: "inherit" });
  const read = (tool, args, env = process.env) =>
    execFileSync(tool, args, {
      cwd,
      env,
      stdio: ["ignore", "pipe", "inherit"],
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    });
  const common = ["--locked", "--features", features];
  if (target !== "web") console.log(buildDesktop(features, process.env));
  if (target === "desktop") return;

  const wasm = "wasm32-unknown-unknown";
  preflight(features, process.env, wasm);
  const { packages, target_directory } = JSON.parse(
    read("cargo", [
      "metadata",
      "--format-version",
      "1",
      "--filter-platform",
      wasm,
      ...common,
    ]),
  );
  const cli = bindgenCli();
  const { fonts } = webInputs(packages, read(cli, ["--version"]).trim());
  const evidence = process.env.GPUI_COMPILER_EVIDENCE === "1";
  const args = [...binaryArgs(features), "--target", wasm];
  const env = {
    ...process.env,
    POD_FONT: join(fonts, "Inter-Regular.ttf"),
    POD_MONO_FONT: join(fonts, "FiraMono-Medium.ttf"),
  };
  const log = read(
    "cargo",
    [...args, "--message-format=json-render-diagnostics"],
    env,
  );
  checkLibraryBuild(log);
  run(process.execPath, [
    "../../node_modules/typescript/bin/tsc",
    "--noEmit",
    "-p",
    "live-web",
  ]);
  run(process.execPath, ["bundle.mjs", features]);
  const assets = resolve(cwd, "../../dist/gpui/assets");
  run(cli, [
    "--out-name",
    "gpui-pods",
    "--target",
    "web",
    "--no-typescript",
    "--out-dir",
    assets,
    join(target_directory, wasm, "release", "kubecmdr-gpui.wasm"),
  ]);
  if (evidence) captureWasm(log, "target/wasm-evidence.json");
  for (const file of [
    join(fonts, "FiraMono-LICENSE"),
    join(fonts, "Inter-LICENSE"),
    join(cwd, "assets", "Lucide-LICENSE"),
  ]) {
    copyFileSync(file, join(assets, "gpui-" + basename(file) + ".txt"));
  }
}

if (typeof import.meta.main !== "boolean") {
  throw Error("GPUI builds require Node 24.2 or newer.");
}

if (import.meta.main) build(profile(process.argv.slice(2), process.env));
