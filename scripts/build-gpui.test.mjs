import test from "node:test";
import assert from "node:assert/strict";
import { profile, webInputs, desktopArtifact } from "./build-gpui.mjs";
import { join } from "node:path";

const full =
  "live,yaml-edits,workload-actions,pod-shells,port-forwards,pod-files,volume-browser";

test("GPUI builds use one feature list and default to read-only", () => {
  assert.deepEqual(profile([], {}), { target: "both", features: "live" });
  for (const target of ["desktop", "web", "both", "--print-features"]) {
    assert.deepEqual(profile(["--full", target], {}), {
      target,
      features: full,
    });
    assert.equal(
      profile([target, "--full"], { GPUI_PORT_FORWARDS: "0" }).features,
      full.replace(",port-forwards", ""),
    );
    assert.equal(
      profile([target], { GPUI_POD_FILES: "1" }).features,
      "live,pod-files",
    );
  }
});

test("GPUI rejects conflicting targets and ambiguous flags before building", () => {
  for (const args of [
    ["--full", "--full"],
    ["web", "both"],
    ["desktop", "--print-features"],
    ["--typo"],
  ])
    assert.throws(() => profile(args, {}));
  for (const value of ["", "false", "true", "01"])
    assert.throws(() => profile(["--full"], { GPUI_YAML_EDITS: value }));
});

test("GPUI uses Cargo's resolved font location and checks the bindgen CLI", () => {
  const fonts = join("local registry", "cosmic-text", "fonts");
  const packages = [
    {
      name: "cosmic-text",
      version: "0.19.0",
      manifest_path: join("local registry", "cosmic-text", "Cargo.toml"),
    },
    { name: "wasm-bindgen", version: "0.2.130" },
  ];
  assert.equal(webInputs(packages, "wasm-bindgen 0.2.130").fonts, fonts);
  assert.throws(() => webInputs(packages, "wasm-bindgen 0.2.129"), /0.2.130/);
  assert.throws(
    () => webInputs(packages.slice(1), "wasm-bindgen 0.2.130"),
    /cosmic-text/,
  );
});

test("package the exact binary reported by Cargo, including explicit target triples", () => {
  const built = {
    reason: "compiler-artifact",
    target: { name: "kubecmdr-gpui", kind: ["bin"] },
    executable: join("cache", "platform", "release", "kubecmdr-gpui"),
  };
  const helper = {
    ...built,
    target: { name: "build-script-build", kind: ["custom-build"] },
  };
  const log = [helper, built, { reason: "build-finished", success: true }]
    .map((m) => JSON.stringify(m))
    .join("\n");
  assert.equal(desktopArtifact(log), built.executable);
  assert.throws(() => desktopArtifact(JSON.stringify(helper)));
  assert.throws(() => desktopArtifact(log + "\n" + log));
});
