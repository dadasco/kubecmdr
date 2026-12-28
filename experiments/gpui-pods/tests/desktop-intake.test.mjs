import test from "node:test";
import assert from "node:assert/strict";
import { gpuiFeatures } from "../../../scripts/compiler.mjs";
import {
  checkAssets,
  compareUnits,
  desktopTarget,
  scanAssets,
} from "./desktop-intake.mjs";

const source = "registry+https://github.com/rust-lang/crates.io-index";
const pkg = {
  name: "gpui",
  version: "0.3.0",
  source,
  checksum: "b".repeat(64),
};
const packages = [{ name: "gpui-pods", version: "0.1.0" }, pkg];
const graph = "gpui-pods v0.1.0\ngpui v0.3.0";
const unit = {
  reason: "compiler-artifact",
  package_id: source + "#gpui@0.3.0",
  target: { kind: ["lib"], name: "gpui" },
  profile: { test: false, opt_level: "2" },
  features: ["default", "font-kit", "wayland", "windows-manifest", "x11"],
};
const root = {
  ...unit,
  package_id: "path+file:///private/project/gpui-pods#0.1.0",
  target: { kind: ["bin"], name: "kubecmdr-gpui" },
  executable: "/private/release/kubecmdr-gpui",
  features: gpuiFeatures,
};
const end = { reason: "build-finished", success: true };
const compare = (...messages) => compareUnits(packages, graph, messages);

test("desktop intake identifies Windows x64 and Apple Silicon products from their headers", () => {
  const pe = Buffer.alloc(256);
  pe.write("MZ");
  pe.writeUInt32LE(128, 60);
  pe.write("PE\0\0", 128);
  pe.writeUInt16LE(0x8664, 132);
  pe.writeUInt16LE(0x20b, 152);
  assert.equal(desktopTarget(pe), "x86_64-pc-windows-msvc");
  const mac = Buffer.from("cffaedfe0c0000010000000002000000", "hex");
  assert.equal(desktopTarget(mac), "aarch64-apple-darwin");
  pe.writeUInt16LE(0xaa64, 132);
  assert.throws(() => desktopTarget(pe));
  pe.writeUInt32LE(0xffffffff, 60);
  assert.throws(() => desktopTarget(pe));
  assert.throws(() => desktopTarget(mac.subarray(0, 7)));
});

test("desktop intake keeps repeated compiler units without local paths", () => {
  const units = compare(
    unit,
    { ...unit, target: { kind: ["custom-build"] } },
    root,
    end,
  );
  assert.deepEqual(
    units.map((u) => u.kind),
    ["lib", "custom-build"],
  );
  assert.equal(units[0].id, "pkg:cargo/gpui@0.3.0");
  assert.ok(!JSON.stringify(units).includes("private"));
});

test("desktop intake rejects partial builds, changed sources, and unrelated targets", () => {
  for (const log of [
    [unit, root],
    [unit, root, { ...end, success: false }],
    [unit, root, end, end],
    [unit, end],
    [unit, root, root, end],
    [unit, { ...root, features: ["live"] }, end],
    [root, end],
    [{ ...unit, target: { kind: ["custom-build"] } }, root, end],
    [unit, { ...unit, package_id: source + "#other@1" }, root, end],
    [
      { ...unit, package_id: "git+https://example.test/x#gpui@0.3.0" },
      root,
      end,
    ],
    [{ ...unit, package_id: "path+file:///private/gpui#0.3.0" }, root, end],
    [{ ...unit, profile: { test: true } }, root, end],
    [{ ...unit, target: { kind: ["example"] } }, root, end],
  ])
    assert.throws(() => compare(...log));
});

test("the desktop scan checks exact bytes without reporting the asset contents", () => {
  const asset = Buffer.from("synthetic image");
  const fixture = (name) => Buffer.concat([asset, Buffer.from(name)]);
  const name = "examples/image/black-cat-typing.gif";
  const report = scanAssets(
    Buffer.concat([
      Buffer.from("prefix"),
      fixture(name),
      Buffer.from("suffix"),
    ]),
    fixture,
  );
  assert.deepEqual(
    report.filter((row) => row.included).map((row) => row.name),
    [name],
  );
  assert.equal(report.length, 7);
  assert.ok(report.every((row) => /^[a-f0-9]{64}$/.test(row.sha256)));
  assert.ok(!JSON.stringify(report).includes("synthetic image"));
  assert.throws(() => scanAssets(asset, () => Buffer.alloc(0)), /empty/i);
});
test("the desktop scan requires the pinned GPUI crate and matching archive checksum", () => {
  assert.throws(
    () => checkAssets(Buffer.alloc(10), [], Buffer.alloc(0)),
    /gpui/i,
  );
  assert.throws(
    () => checkAssets(Buffer.alloc(10), [pkg], Buffer.from("corrupt")),
    /checksum/i,
  );
});

test("compiler evidence preserves project features without local paths", () => {
  const locals = [];
  compareUnits(packages, graph, [unit, root, end], locals);
  assert.deepEqual(locals, [
    { id: "pkg:cargo/gpui-pods@0.1.0", kind: "bin", features: gpuiFeatures },
  ]);
});

test("the compiler trace retains the GPUI build script without local paths", () => {
  const local = [];
  compareUnits(
    packages,
    graph,
    [unit, { ...root, target: { kind: ["custom-build"] } }, root, end],
    local,
  );
  assert.deepEqual(
    local.map(({ kind }) => kind),
    ["custom-build", "bin"],
  );
  assert.ok(local.every((u) => u.id === "pkg:cargo/gpui-pods@0.1.0"));
});
