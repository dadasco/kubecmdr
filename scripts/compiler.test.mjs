import test from "node:test";
import assert from "node:assert/strict";
import {
  readFileSync,
  mkdtempSync,
  mkdirSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  verifyCompiler,
  verifyEmbeddedWasm,
  checkLibraryUnit,
  checkLibraryBuild,
  checkInventoryEdges,
} from "./compiler.mjs";
import { scopes, targets } from "./restrictions.mjs";
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const lock = hash(readFileSync("Cargo.lock"));
const lib = (name) => ({ name, kind: "lib", features: [], version: "1.0.0" });
function fixture(target, sha256 = hash("binary")) {
  const name = targets.get(target);
  const kind =
    target === "wasm32-unknown-unknown" ? "wasm" : name.split("-")[1];
  const features =
    kind === "desktop"
      ? ["custom-protocol"]
      : kind === "wasm"
        ? [
            "live",
            "pod-files",
            "pod-shells",
            "port-forwards",
            "volume-browser",
            "workload-actions",
            "yaml-edits",
          ]
        : [];
  const required = {
    desktop: ["tauri", "kubecmdr-core"],
    server: ["kubecmdr-core", "kubecmdr-engine"],
    wasm: ["wasm-bindgen", "kubecmdr-model", "gpui", "gpui_platform_web"],
  };
  return {
    kind,
    target,
    sha256,
    lockSHA256:
      kind === "wasm"
        ? hash(readFileSync("experiments/gpui-pods/Cargo.lock"))
        : lock,
    features,
    units: [
      {
        name,
        kind: "bin",
        features,
        version: "0.1.0",
      },
      ...required[kind].map(lib),
    ],
  };
}
test("every supported compiler trace excludes all restricted units, including build scripts", () => {
  for (const target of targets.keys()) {
    const e = fixture(target);
    const check = (patch) =>
      verifyCompiler({ ...e, ...patch }, e.kind, e.sha256);
    check({});
    for (const key of [
      "lockSHA256",
      "target",
      "units",
      "kind",
      "sha256",
      "features",
    ])
      assert.throws(() => check({ [key]: undefined }));
    for (const units of [
      [],
      e.units.slice(1),
      e.units.slice(0, -1),
      e.units.concat(e.units[0]),
    ])
      assert.throws(() => check({ units }));
    assert.throws(() => check({ features: ["unexpected"] }));
    assert.throws(() => check({ lockSHA256: "0".repeat(64) }));
    assert.throws(() => check({ target: "x86_64-unknown-linux-gnu" }));
    for (const id of scopes.keys()) {
      const name = id.split("/")[1].split("@")[0];
      for (const kind of ["lib", "custom-build", "proc-macro"]) {
        assert.throws(
          () => check({ units: e.units.concat({ ...lib(name), kind }) }),
          /restricted unit/,
        );
      }
    }
  }
});
test("server and WASM build traces must identify the same embedded bytes", () => {
  const module = Buffer.from("0061736d01000000000100", "hex");
  const bytes = Buffer.concat([Buffer.from("server"), module]);
  const server = fixture("aarch64-unknown-linux-musl", hash(bytes));
  const wasm = fixture("wasm32-unknown-unknown", hash(module));
  server.wasm = { offset: 6, size: module.length, sha256: wasm.sha256 };
  verifyEmbeddedWasm(bytes, server, wasm);
  for (const patch of [
    { offset: -1 },
    { offset: 4 },
    { size: 0 },
    { size: module.length + 1 },
    { sha256: server.sha256 },
  ]) {
    assert.throws(() =>
      verifyEmbeddedWasm(
        bytes,
        { ...server, wasm: { ...server.wasm, ...patch } },
        wasm,
      ),
    );
  }
  assert.throws(() =>
    verifyEmbeddedWasm(bytes, server, { ...wasm, sha256: server.sha256 }),
  );
  assert.throws(() =>
    verifyEmbeddedWasm(Buffer.concat([bytes, module]), server, wasm),
  );
});
function temp(t) {
  const dir = mkdtempSync(join(tmpdir(), "compiler evidence "));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}
test("Windows finish compares packaged code and binds final signed bytes", (t) => {
  const dir = temp(t);
  mkdirSync(join(dir, "compiler"));
  const app = Buffer.alloc(1024);
  const pe = 0x80;
  app.writeUInt32LE(pe, 60);
  app.writeUInt32LE(0x4550, pe);
  app.writeUInt16LE(0x8664, pe + 4);
  app.writeUInt16LE(1, pe + 6);
  app.writeUInt16LE(240, pe + 20);
  const section = pe + 24 + 240;
  app.write(".text", section);
  app.writeUInt32LE(64, section + 16);
  app.writeUInt32LE(512, section + 20);
  const exe = join(dir, "kubecmdr.exe");
  writeFileSync(exe, app);
  const build = fixture("x86_64-pc-windows-msvc");
  build.code = hash(app.subarray(512, 576));
  writeFileSync(
    join(dir, "compiler/desktop-build.json"),
    JSON.stringify(build),
  );
  const run = () =>
    execFileSync(process.execPath, ["scripts/compiler.mjs", "finish", exe], {
      env: { ...process.env, CARGO_TARGET_DIR: dir },
      stdio: "pipe",
    });
  run();
  const result = JSON.parse(readFileSync(join(dir, "compiler/desktop.json")));
  verifyCompiler(result, "desktop", hash(app));
  app[530] = 1;
  writeFileSync(exe, app);
  assert.throws(run, /packaged program differs/);
});
test("Alpine Cargo messages identify the actual release server and WASM asset", (t) => {
  const dir = temp(t);
  const release = join(dir, "target/release");
  const assets = join(dir, "dist/gpui/assets");
  mkdirSync(release, { recursive: true });
  mkdirSync(assets, { recursive: true });
  const module = Buffer.from("0061736d01000000000100", "hex");
  const bytes = Buffer.concat([Buffer.from("server"), module]);
  const executable = join(release, "kubecmdr-server");
  writeFileSync(executable, bytes);
  writeFileSync(join(assets, "gpui-pods_bg.wasm"), module);
  const wasm = fixture("wasm32-unknown-unknown", hash(module));
  writeFileSync(join(dir, "target/wasm-evidence.json"), JSON.stringify(wasm));
  writeFileSync(join(dir, "Cargo.lock"), readFileSync("Cargo.lock"));
  mkdirSync(join(dir, "experiments/gpui-pods"), { recursive: true });
  writeFileSync(
    join(dir, "experiments/gpui-pods/Cargo.lock"),
    readFileSync("experiments/gpui-pods/Cargo.lock"),
  );
  const server = fixture("x86_64-unknown-linux-musl", hash(bytes));
  writeFileSync(join(dir, "server-host.txt"), "host: " + server.target + "\n");
  const messages = server.units.map((u) => ({
    reason: "compiler-artifact",
    target: { name: u.name, kind: [u.kind] },
    profile: { opt_level: "3", test: false },
    package_id: "path+file:///app/crates/server#" + u.name + "@" + u.version,
    features: u.features,
    executable,
    filenames: [executable],
  }));
  const log = join(dir, "server.jsonl");
  const run = () =>
    execFileSync(
      process.execPath,
      [resolve("scripts/compiler.mjs"), "server"],
      { cwd: dir, stdio: "pipe" },
    );
  writeFileSync(log, messages.map((m) => JSON.stringify(m)).join("\n"));
  assert.throws(run, /incomplete build/);
  messages.push({ reason: "build-finished", success: true });
  writeFileSync(log, messages.map((m) => JSON.stringify(m)).join("\n"));
  run();
  const result = JSON.parse(
    readFileSync(join(dir, "target/server-evidence.json")),
  );
  verifyEmbeddedWasm(bytes, result, wasm);
});

test("the hosted module requires the full GPUI feature set and its own lock", () => {
  const wasm = fixture("wasm32-unknown-unknown");
  const check = (patch) =>
    verifyCompiler({ ...wasm, ...patch }, "wasm", wasm.sha256);
  assert.throws(() => check({ lockSHA256: lock }), /lockfile/);
  const [root, ...rest] = wasm.units;
  const gpui = {
    ...lib("gpui"),
    version: "0.3.0",
    features: ["default", "font-kit", "wayland", "windows-manifest", "x11"],
  };
  const reviewed = wasm.units.map((unit) =>
    unit.name === "gpui" ? gpui : unit,
  );
  check({ units: reviewed });
  for (const units of [
    reviewed.filter((unit) => unit.name !== "gpui_platform_web"),
    reviewed.concat({ ...lib("dwrote"), version: "0.11.5" }),
    reviewed.concat({ ...lib("read-fonts"), version: "0.41.0" }),
    reviewed.map((unit) => (unit === gpui ? { ...gpui, features: [] } : unit)),
  ])
    assert.throws(() => check({ units }));
  for (const patch of [{ name: "kubecmdr-wasm" }, { kind: "cdylib" }])
    assert.throws(
      () => check({ units: [{ ...root, ...patch }, ...rest] }),
      /Cargo root/,
    );
  const features = ["live"];
  assert.throws(
    () => check({ features, units: [{ ...root, features }, ...rest] }),
    /features/,
  );
});

test("GPUI library scope excludes tests, examples and unreviewed features", () => {
  const id = "pkg:cargo/gpui@0.3.0";
  const unit = {
    profile: { test: false },
    target: { kind: ["lib"] },
    features: ["default", "font-kit", "wayland", "windows-manifest", "x11"],
  };
  checkLibraryUnit(id, unit);
  checkLibraryUnit(id, { ...unit, target: { kind: ["custom-build"] } });
  for (const patch of [
    { profile: { test: true } },
    { target: { kind: ["example"] } },
    { target: { kind: ["bin"] } },
    { features: [...unit.features, "test-support"] },
    { features: [] },
  ])
    assert.throws(
      () => checkLibraryUnit(id, { ...unit, ...patch }),
      /library scope/,
    );
});

test("the compiler trace requires a registry GPUI library and checks every unit", () => {
  const gpui = {
    reason: "compiler-artifact",
    package_id:
      "registry+https://github.com/rust-lang/crates.io-index#gpui@0.3.0",
    profile: { test: false },
    target: { kind: ["lib"] },
    features: ["default", "font-kit", "wayland", "windows-manifest", "x11"],
  };
  const check = (...messages) =>
    checkLibraryBuild(messages.map((m) => JSON.stringify(m)).join("\n"));
  check(gpui);
  assert.throws(
    () => check({ ...gpui, target: { kind: ["custom-build"] } }),
    /Missing reviewed/,
  );
  assert.throws(
    () => check(gpui, { ...gpui, profile: { test: true } }),
    /library scope/,
  );
  assert.throws(
    () =>
      check(gpui, {
        ...gpui,
        package_id: "path+file:///private/gpui#gpui@0.3.0",
      }),
    /Unexpected source/,
  );
});

test("read-fonts library checks exclude tests, build scripts and fixture features", () => {
  for (const [id, features] of [
    ["pkg:cargo/read-fonts@0.37.0", ["libm", "std"]],
    ["pkg:cargo/read-fonts@0.47.0", ["std"]],
    ["pkg:cargo/read-fonts@0.41.0", ["experimental_font_api", "std"]],
  ]) {
    const unit = {
      profile: { test: false },
      target: { kind: ["lib"] },
      features,
    };
    checkLibraryUnit(id, unit);
    for (const patch of [
      { profile: { test: true } },
      { target: { kind: ["custom-build"] } },
      { features: [...features, "codegen_test"] },
      { features: [...features, "scaler_test"] },
    ])
      assert.throws(
        () => checkLibraryUnit(id, { ...unit, ...patch }),
        /library scope/,
      );
  }
});

test("the pre-build check refuses normal, repeated and build-only inventory packages", () => {
  const root = "gpui-pods v0.1.0 (/private/project)\n";
  checkInventoryEdges(root + "nom v7.0.0");
  for (const entry of [
    "nom v8.0.0",
    "nom v8.0.0 (*)",
    "nom v8.0.0 (proc-macro)",
    "rav1e v0.8.1",
    "mac-notification-sys v0.6.16",
  ])
    assert.throws(() => checkInventoryEdges(root + entry), /Inventory-only/);
  assert.throws(() => checkInventoryEdges(""), /graph/);
});

test("preflight checks each scoped library occurrence before compilation", () => {
  const root = "gpui-pods v0.1.0 features=live\n";
  const lib = "winnow v0.7.15 features=alloc,default,std";
  checkInventoryEdges(root + lib + "\n" + lib + " (*)");
  for (const bad of [
    "winnow v0.7.15",
    lib + ",unstable-doc",
    lib + " (other)",
    "read-fonts v0.41.0 features=std",
    "gpui v0.3.0 features=default",
  ]) {
    assert.throws(
      () => checkInventoryEdges(root + lib + "\n" + bad),
      /library scope/,
    );
  }
});

test("winnow documentation and test units remain outside build intake", () => {
  const id = "pkg:cargo/winnow@0.7.15";
  const lib = {
    profile: { test: false },
    target: { kind: ["lib"] },
    features: ["alloc", "default", "std"],
  };
  checkLibraryUnit(id, lib);
  assert.throws(
    () =>
      checkLibraryUnit(id, {
        ...lib,
        features: [...lib.features, "unstable-doc"],
      }),
    /library scope/,
  );
  assert.throws(
    () => checkLibraryUnit(id, { ...lib, profile: { test: true } }),
    /library scope/,
  );
});

test("Windows GPUI requires its own lock, full features and native platform", () => {
  const wasm = fixture("wasm32-unknown-unknown");
  const e = {
    ...wasm,
    kind: "windows-gpui",
    target: "x86_64-pc-windows-msvc",
    units: [
      wasm.units[0],
      lib("kubecmdr-core"),
      lib("kubecmdr-engine"),
      lib("kubecmdr-model"),
      {
        ...lib("gpui"),
        version: "0.3.0",
        features: ["default", "font-kit", "wayland", "windows-manifest", "x11"],
      },
      lib("gpui_platform_windows"),
    ],
  };
  const check = (patch) => verifyCompiler({ ...e, ...patch }, e.kind, e.sha256);
  check({});
  for (const patch of [
    { target: wasm.target },
    { target: "aarch64-apple-darwin" },
    { lockSHA256: lock },
    { features: ["custom-protocol"] },
    { features: ["live"] },
    { units: e.units.slice(0, -1).concat(lib("gpui_platform_web")) },
    { units: e.units.concat({ ...lib("dwrote"), version: "0.11.5" }) },
    { units: e.units.concat(lib("tauri")) },
    { units: e.units.concat({ ...lib("other"), kind: "bin" }) },
    {
      units: [{ ...e.units[0], name: "kubecmdr-desktop" }, ...e.units.slice(1)],
    },
  ])
    assert.throws(() => check(patch));
});
