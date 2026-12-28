import test from "node:test";
import assert from "node:assert/strict";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  readFileSync,
  writeFileSync,
  mkdtempSync,
  rmSync,
  mkdirSync,
} from "node:fs";
import {
  checkGraph,
  graphHash,
  macInventoryPins,
  reviewGraph,
  matchUnits,
  vendorTree,
  desktopPayload,
  checkOccurrences,
  checkNative,
  restrictedScope,
  scopes,
  targets,
} from "./restrictions.mjs";
import { findings } from "./supply.mjs";

const policy = JSON.parse(readFileSync("policy/dependencies.json"));
test("only eleven exact restricted records can use inventory exceptions", () => {
  assert.equal(scopes.size, 11);
  for (const [id, scope] of scopes) {
    const a = policy.approvals[id];
    assert.equal(a.scope, scope);
    const row = {
      id,
      integrity: a.integrity,
      license: a.license,
      notice: "text",
      attribution: "holder",
    };
    assert.ok(findings([row], [], policy, policy.reviewedOn).length);
    assert.equal(restrictedScope(row, { ...a, scope: undefined }), false);
    assert.equal(restrictedScope({ ...row, id: id + "1" }, a), false);
  }
});
test("all five graphs reject restricted compilation including renamed versions", () => {
  assert.equal(targets.size, 5);
  for (const [target, app] of targets) {
    const root =
      app +
      " v1.0.0 (/root) " +
      (app.endsWith("desktop")
        ? "custom-protocol"
        : app === "gpui-pods"
          ? "live,pod-files,pod-shells,port-forwards,volume-browser,workload-actions,yaml-edits"
          : "");
    const lines = root + "\nserde v1.0.0 derive";
    checkGraph(target, lines);
    for (const bad of [
      "",
      root,
      root + " extra\nserde v1",
      lines + "\ndbus v0.1.0",
      lines + "\nlibdbus-sys v0.2.7 vendored",
      lines + "\nobjc2-core-graphics v0.3.2",
    ])
      assert.throws(() => checkGraph(target, bad));
  }
  assert.throws(() => checkGraph("unknown", ""));
});
test("only the arm64 macOS app metadata may mention the two identifiers", () => {
  const component = {
    name: "objc2-core-graphics",
    purl: "pkg:cargo/objc2-core-graphics@0.3.2",
    properties: [
      {
        name: "syft:package:foundBy",
        value: "cargo-auditable-binary-cataloger",
      },
      {
        name: "syft:location:0:path",
        value: "/Contents/MacOS/kubecmdr-desktop",
      },
    ],
  };
  const mac = "aarch64-apple-darwin";
  checkOccurrences([component], mac);
  for (const bad of [
    { properties: [] },
    { purl: component.purl + "1" },
    { name: "dbus", purl: "pkg:cargo/dbus@0.9.12" },
    { name: "libdbus-1", purl: undefined },
    { name: "media-types", purl: "pkg:deb/debian/media-types@13" },
    {
      properties: [
        ...component.properties,
        { name: "syft:location:1:path", value: "/src" },
      ],
    },
  ])
    assert.throws(() => checkOccurrences([{ ...component, ...bad }], mac));
  for (const target of targets.keys())
    if (target !== mac)
      assert.throws(() => checkOccurrences([component], target));
  for (const name of [
    "libdbus-1.so.3",
    "DBUS-1.dll",
    "dbus_connection_open",
    "libdbus.dylib",
  ])
    assert.throws(() => checkNative(Buffer.from(name)));
});

test("bind review to runtime dependency features and actual compiler units", () => {
  const units = [
    "kubecmdr-desktop@0.2.0 custom-protocol",
    "example@0.3.2 alpha,beta",
  ];
  assert.equal(
    graphHash(units),
    graphHash(["kubecmdr-desktop@0.2.1 custom-protocol", units[1]]),
  );
  assert.notEqual(graphHash(units), graphHash([units[0], units[1] + ",extra"]));
  const build = {
    units: [
      {
        name: "kubecmdr-desktop",
        version: "0.2.0",
        features: ["custom-protocol"],
      },
      { name: "example", version: "0.3.2", features: ["beta", "alpha"] },
    ],
  };
  matchUnits(units, build);
  for (const field of ["name", "version", "features"]) {
    const bad = structuredClone(build);
    bad.units[1][field] = field === "features" ? ["alpha"] : "different";
    assert.throws(() => matchUnits(units, bad));
  }
});
test("vendored file bytes, relative paths and submodule revisions are part of the approval", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "vendor-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "one");
  writeFileSync(file, "raw");
  const digest = vendorTree(dir, "abc");
  assert.notEqual(digest, vendorTree(dir, "def"));
  writeFileSync(file, "changed");
  assert.notEqual(digest, vendorTree(dir, "abc"));
  rmSync(file);
  writeFileSync(join(dir, "two"), "raw");
  assert.notEqual(digest, vendorTree(dir, "abc"));
});
test("reject additional desktop source exports, native libraries and invalid checksums", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "windows-payload-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const scan = () => desktopPayload(dir, "x86_64-pc-windows-msvc");
  const hash =
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
  for (const [sub, file] of [
    ["portable", "kubecmdr.exe"],
    ["installer", "kubecmdr-setup.exe"],
  ]) {
    mkdirSync(join(dir, sub));
    writeFileSync(join(dir, sub, file), "abc");
    writeFileSync(
      join(dir, sub, file + ".sha256"),
      hash + "  " + file + "\r\n",
    );
  }
  assert.equal(scan().sha256, hash);
  for (const file of ["dbus.crate", "dbus-1.dll", "lib.rs"]) {
    writeFileSync(join(dir, file), "extra");
    assert.throws(scan, /unexpected/);
    rmSync(join(dir, file));
  }
  const certs = ["portable", "installer"].map((dirName) =>
    join(dir, dirName, "kubecmdr-preview.cer"),
  );
  for (const cert of certs) writeFileSync(cert, "abc");
  assert.throws(scan, /unexpected/);
  const preview = () => desktopPayload(dir, "x86_64-pc-windows-msvc", hash);
  assert.equal(preview().sha256, hash);
  writeFileSync(certs[0], "other");
  assert.throws(preview, /certificate mismatch/);
  for (const cert of certs) rmSync(cert);
  assert.throws(preview, /missing/);
  writeFileSync(join(dir, "portable/kubecmdr.exe"), "different");
  assert.throws(scan, /checksum/);
});

test("every runtime graph needs an exact trusted pin", () => {
  const pins = JSON.parse(readFileSync("policy/runtime-graphs.json"));
  const hash = "a".repeat(64);
  assert.throws(() => reviewGraph("unknown", hash, hash), /unreviewed/);
  for (const target of targets.keys()) {
    const pin = pins[target];
    reviewGraph(target, pin, pin);
    for (const [expected, actual] of [
      [undefined, pin],
      [pin, "0".repeat(64)],
      [undefined, undefined],
      ["invalid", "invalid"],
    ]) {
      assert.throws(() => reviewGraph(target, expected, actual), /unreviewed/);
    }
  }
});

test("Mac inventory changes only the three reviewed non-desktop graphs", () => {
  const ordinary = JSON.parse(readFileSync("policy/runtime-graphs.json"));
  assert.deepEqual(macInventoryPins(), {
    ...ordinary,
    ...{
      "aarch64-unknown-linux-musl":
        "17d71b56b08b71cafaa3206c86dcc776193992e8b9641f9a4818f6b7eee2215c",
      "x86_64-unknown-linux-musl":
        "17d71b56b08b71cafaa3206c86dcc776193992e8b9641f9a4818f6b7eee2215c",
      "wasm32-unknown-unknown":
        "aea53ee05976b7c2a65fcf5407d26b3f568bfbc87fe820c0fd2c6c6c1f8e4527",
    },
  });
  for (const [target, hash] of Object.entries(macInventoryPins())) {
    if (ordinary[target] !== hash)
      assert.throws(() => reviewGraph(target, ordinary[target], hash));
  }
});

test("the browser requires the full GPUI graph and rejects the former client", () => {
  const wasm = "wasm32-unknown-unknown";
  const old = "kubecmdr-wasm v0.3.3\nkubecmdr-model v0.1.0";
  const gpui =
    "gpui-pods v0.1.0 live,pod-files,pod-shells,port-forwards,volume-browser,workload-actions,yaml-edits\ngpui v0.3.0";
  checkGraph(wasm, gpui);
  assert.throws(() => checkGraph(wasm, old));
  assert.throws(() => checkGraph(wasm, gpui.replace("pod-files,", "")));
  assert.throws(() => checkGraph(wasm, gpui + "\ndbus v0.9.12"));
});

test("Windows release checks use the GPUI graph independently of historical inventory", () => {
  const target = "x86_64-pc-windows-msvc";
  const native =
    "gpui-pods v0.1.0 (C:/work) live,pod-files,pod-shells,port-forwards,volume-browser,workload-actions,yaml-edits\nserde v1.0.0 derive";
  const old =
    "kubecmdr-desktop v0.3.3 (C:/work) custom-protocol\nserde v1.0.0 derive";
  checkGraph(target, native, true);
  checkGraph(target, old);
  assert.throws(() => checkGraph(target, old, true));
  assert.throws(() => checkGraph(target, native));
  assert.throws(() =>
    checkGraph(target, native + "\nlibdbus-sys v0.2.7", true),
  );
  assert.throws(() =>
    checkGraph(target, native.replace("pod-files,", ""), true),
  );
});

test("Windows build drift reports its digest and activated identifiers without exposing the graph", async () => {
  const { checkWindowsBuildGraph } = await import("./restrictions.mjs");
  const graph = ["ntapi v0.4.3 features=", "private v1.0.0 features=example"];
  assert.throws(
    () => checkWindowsBuildGraph(graph),
    (e) =>
      /Unreviewed Windows build graph [a-f0-9]{64} \(2 entries\).*pkg:cargo\/ntapi@0\.4\.3/.test(
        e.message,
      ) && !e.message.includes("private"),
  );
});
