import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { parse } from "yaml";
import {
  gpuiSuites,
  runGpuiInputChecks,
  runWindowsPackaging,
  runPodsReplay,
  testArgs,
  verifyPrivateStore,
  verifyResults,
} from "./parity.mjs";

test("each native host scenario must explicitly pass", () => {
  const lines = [
    "test oidc_hosts_desktop ... ok",
    "test oidc_hosts_two_tabs ... ok",
    "test oidc_hosts_revocation_closes_live_and_verifying_shells ... ok",
    "test oidc_hosts_profiles_do_not_share_private_rotations ... ok",
  ];
  verifyResults(lines.join("\r\n"));
  assert.throws(() =>
    verifyResults("running 0 tests\ntest result: ok. 0 passed"),
  );
  for (const line of lines) {
    for (const replacement of [
      "",
      line.replace("ok", "ignored"),
      line + "ay",
    ]) {
      assert.throws(() =>
        verifyResults(lines.join("\n").replace(line, replacement)),
      );
    }
  }
});

const jobs = (name) =>
  parse(readFileSync(".github/workflows/" + name + ".yml", "utf8")).jobs;
for (const [platform, runner, release] of [
  ["macos", "macos-15", "workspace"],
  ["windows", "windows-2022", "windows-tests"],
]) {
  test(
    platform + " runs the shared suites on maintainer PRs and releases",
    () => {
      const parity = jobs("parity");
      const native = parity["windows-native"];
      const required = parity["parity-" + platform];
      if (native) {
        assert.equal(required["runs-on"], "ubuntu-24.04");
        assert.equal(required.steps.length, 1);
        assert.equal(required.steps[0].name, "Verify App evidence");
        assert.ok(
          !required.steps[0].if && !required.steps[0]["continue-on-error"],
        );
        assert.equal(
          required.needs,
          platform === "windows" ? "windows-native" : undefined,
        );
      }
      const prJob = native
        ? platform === "windows"
          ? native
          : null
        : required;
      for (const [job, mode] of [
        ...(prJob ? [[prJob, ""]] : []),
        [
          jobs("versioned")[release],
          platform === "macos" ? " --workspace" : " --windows",
        ],
      ]) {
        assert.equal(job["runs-on"], runner);
        const commands = job.steps
          .filter((s) => !s.if && !s["continue-on-error"])
          .flatMap((s) => s.run?.trim().split("\n") ?? []);
        const native = job.steps.find((s) => s.env?.RUSTC_WRAPPER);
        assert.equal(native.shell, "bash");
        assert.deepEqual(native.run.trim().split("\n").slice(0, 4), [
          "set -e",
          "sccache --start-server",
          "node scripts/parity.mjs" + mode,
          "node scripts/parity.mjs" + mode + " --private-store",
        ]);
        assert.ok(native.run.trim().endsWith("sccache --stop-server"));
        for (const command of [
          "npm ci",
          "npm run build:desktop",
          "rustup target add wasm32-unknown-unknown",
          "node scripts/ci-tool.mjs wasm-bindgen",
          "npm run build:web",
          "npm test -- --run",
          "node scripts/ci-tool.mjs sccache",
          "node scripts/parity.mjs" + mode,
          "node scripts/parity.mjs" + mode + " --private-store",
          "sccache --stop-server",
        ]) {
          const pos = commands.indexOf(command);
          assert.ok(pos >= 0, command);
          commands.splice(0, pos + 1);
        }
        if (platform === "windows") {
          const secure = job.steps.findIndex(
            (s) =>
              s.run === "./scripts/private-temp.ps1" &&
              !s.if &&
              !s["continue-on-error"],
          );
          assert.ok(
            secure >= 0 &&
              secure <
                job.steps.findIndex((s) =>
                  /^(cargo test|node scripts\/parity)/m.test(s.run),
                ),
          );
        }
      }
    },
  );
}

test("release suites retain workspace coverage and the Windows package union", () => {
  const workspace = testArgs("--workspace");
  assert.deepEqual(workspace.slice(0, 4), [
    "test",
    "--locked",
    "--no-fail-fast",
    "--workspace",
  ]);
  assert.ok(!workspace.includes("--lib") && !workspace.includes("--tests"));
  const windows = testArgs("--windows");
  assert.deepEqual(
    windows.filter((x) => x.startsWith("kubecmdr-")).sort(),
    ["cluster", "core", "desktop", "engine", "google", "local", "server"].map(
      (x) => "kubecmdr-" + x,
    ),
  );
  assert.ok(!windows.includes("--lib") && !windows.includes("--tests"));
  assert.throws(() => testArgs("--unknown"));
});

test("private store test keeps the same package graph and runs ignored tests", () => {
  for (const mode of [undefined, "--windows", "--workspace"]) {
    const args = testArgs(mode, true);
    const base = testArgs(mode);
    assert.deepEqual(
      args.slice(0, args.indexOf("--lib")),
      base.slice(0, base.indexOf(mode ? "--" : "--lib")),
    );
    assert.deepEqual(args.slice(-8), [
      "--lib",
      "private_native_round_trip",
      "--",
      "--ignored",
      "--format",
      "pretty",
      "--color",
      "never",
    ]);
  }
});

test("a missing or ignored private store test blocks parity", () => {
  const line = "test oidc::private::private_native_round_trip ... ok";
  verifyPrivateStore(line + "\r\n");
  for (const bad of [
    "running 0 tests",
    line.replace("ok", "ignored"),
    line.replace("oidc", "other"),
    line + "ay",
  ])
    assert.throws(() => verifyPrivateStore(bad));
});

test("versioned builds run the same locked all-feature suite as both PR hosts", () => {
  const command = JSON.parse(readFileSync("package.json")).scripts["test:gpui"];
  assert.equal(
    command,
    "cargo test --manifest-path experiments/gpui-pods/Cargo.toml --locked --all-features",
  );
  const full = gpuiSuites(undefined, false).filter(({ args }) =>
    args.includes("--all-features"),
  );
  assert.equal(full.length, 1);
  const args = full[0].args;
  assert.deepEqual(args.slice(0, args.indexOf("--")), [
    "test",
    "--locked",
    "--manifest-path",
    "experiments/gpui-pods/Cargo.toml",
    "--all-features",
  ]);
  for (const platform of ["workspace", "windows-tests"]) {
    const steps = jobs("versioned")[platform].steps;
    assert.equal(
      steps.filter(
        (s) =>
          s.run === "npm run test:gpui" && !s.if && !s["continue-on-error"],
      ).length,
      1,
    );
  }
});

test("both PR hosts must pass the default and full GPUI desktop scenarios", () => {
  const suites = gpuiSuites(undefined, false);
  assert.equal(suites.length, 2);
  const [preview, full] = suites;
  for (const suite of suites) {
    assert.deepEqual(suite.args.slice(0, 4), [
      "test",
      "--locked",
      "--manifest-path",
      "experiments/gpui-pods/Cargo.toml",
    ]);
    assert.ok(!suite.args.includes("--ignored"));
    assert.throws(() => suite.verify("running 0 tests"));
  }
  assert.ok(
    preview.args.includes("live") && !preview.args.includes("--all-features"),
  );
  assert.ok(
    full.args.includes("--all-features") && !full.args.includes("--bin"),
  );
  const names = [
    "isolated_desktop_profile_and_read_boundary",
    "desktop_profile_discovers_lists_and_watches_pods",
    "desktop_profile_import_cancel_and_forget",
    "desktop_recovery_checks_the_selected_binding_and_attempt",
    "desktop_forward_round_trip",
    "desktop_pty_round_trip",
    "desktop_volume_browser_uses_one_helper_and_cleans_up",
  ];
  const lines = names.map((n) => "test adapter::" + n + " ... ok");
  preview.verify(lines.slice(0, 4).join("\n"));
  full.verify(lines.join("\r\n"));
  for (const [i, line] of lines.entries()) {
    const ignored = lines
      .join("\n")
      .replace(line, line.replace("ok", "ignored"));
    assert.throws(() => full.verify(ignored));
    if (i < 4) assert.throws(() => preview.verify(ignored));
  }
  for (const mode of [undefined, "--windows", "--workspace"]) {
    assert.deepEqual(gpuiSuites(mode, true), []);
    if (mode) assert.deepEqual(gpuiSuites(mode, false), []);
  }
});

test("native PR jobs require the GPUI input checks once, outside private-store and release runs", () => {
  const calls = [];
  for (const mode of [undefined, "--windows", "--workspace"]) {
    for (const privateStore of [false, true]) {
      runGpuiInputChecks(mode, privateStore, (...args) => calls.push(args));
    }
  }
  assert.deepEqual(calls, [
    [
      process.execPath,
      ["--test", "scripts/gpui-ci.test.mjs"],
      { stdio: "inherit" },
    ],
  ]);
  assert.throws(
    () =>
      runGpuiInputChecks(undefined, false, () => {
        throw Error("failed input check");
      }),
    /failed input check/,
  );
});

test("both desktops run the complete Pods replay once in their existing native job", () => {
  const expected = [
    [process.execPath, "--test", "tests/native-replay.test.mjs"],
    [process.execPath, "tests/benchmark.mjs"],
    ["cargo", "build", "--locked", "--release", "--bin", "gpui-pods"],
    ["cargo", "test", "--locked", "--release"],
    [process.execPath, "tests/native-replay.mjs"],
  ];
  for (const platform of ["darwin", "win32"]) {
    const commands = [];
    const record = (file, args, options) => {
      assert.equal(options.cwd, "experiments/gpui-pods");
      assert.equal(options.stdio, "inherit");
      commands.push([file, ...args]);
    };
    runPodsReplay(platform, false, record);
    runPodsReplay(platform, true, record);
    assert.deepEqual(commands, expected);
    assert.throws(
      () =>
        runPodsReplay(platform, false, () => {
          throw Error("failed check");
        }),
      /failed check/,
    );
  }
});

test("only the hosted Windows PR pass installs a disposable unsigned package", () => {
  const env = {
    GITHUB_EVENT_NAME: "pull_request",
    GITHUB_ACTIONS: "true",
    RUNNER_ENVIRONMENT: "github-hosted",
  };
  const calls = [];
  const run = (os, mode, privateStore, context = env) =>
    runWindowsPackaging(os, mode, privateStore, context, (...args) =>
      calls.push(args),
    );
  run("darwin", undefined, false);
  run("win32", "--windows", false);
  run("win32", undefined, true);
  run("win32", undefined, false, {});
  run("win32", undefined, false, { ...env, GITHUB_EVENT_NAME: "push" });
  run("win32", undefined, false, { ...env, RUNNER_ENVIRONMENT: "self-hosted" });
  assert.equal(calls.length, 0);
  run("win32", undefined, false);
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0].slice(0, 2), [
    "pwsh",
    ["-NoProfile", "-File", "scripts/test-windows-package.ps1"],
  ]);
  assert.throws(
    () =>
      runWindowsPackaging("win32", undefined, false, env, () => {
        throw Error("installer failed");
      }),
    /installer failed/,
  );
  const script = readFileSync("scripts/test-windows-package.ps1", "utf8");
  assert.match(
    script,
    /ARTIFACT_KIND = 'unsigned'[\s\S]*build-windows-gpui.ps1[\s\S]*gpui-windows.mjs" bundle[\s\S]*verify-windows.ps1[\s\S]*gpui-windows.mjs" finish/,
  );
  assert.doesNotMatch(
    script,
    /build-signed-windows|build-windows-preview|azure|upload-artifact/i,
  );
});

test("the Windows package rehearsal keeps the existing test cache responsive and propagates failures", async (t) => {
  const { runUncachedPackage } = await import("./parity.mjs");
  const { EventEmitter } = await import("node:events");
  t.mock.timers.enable({ apis: ["setInterval"] });
  const child = new EventEmitter();
  const calls = [];
  const start = () =>
    runUncachedPackage(
      "pwsh",
      [],
      { stdio: "inherit" },
      () => child,
      (...args) => {
        calls.push(args.slice(0, 2));
      },
    );
  const success = start();
  t.mock.timers.tick(9 * 60_000);
  assert.ok(calls.length >= 2);
  assert.deepEqual(calls[0], ["sccache", ["--show-stats"]]);
  child.emit("close", 0);
  await success;
  const stopped = calls.length;
  t.mock.timers.tick(12 * 60_000);
  assert.equal(calls.length, stopped);
  const failure = start();
  child.emit("close", 1);
  await assert.rejects(failure, /Windows package/);
  const missing = start();
  child.emit("error", Error("missing shell"));
  await assert.rejects(missing, /missing shell/);
  t.mock.timers.tick(12 * 60_000);
  assert.equal(calls.length, stopped);
});

test("failed statistics reads cannot produce a successful package check", async (t) => {
  const { runUncachedPackage } = await import("./parity.mjs");
  const { EventEmitter } = await import("node:events");
  t.mock.timers.enable({ apis: ["setInterval"] });
  const child = new EventEmitter();
  const result = runUncachedPackage(
    "pwsh",
    [],
    {},
    () => child,
    () => {
      throw Error("statistics failed");
    },
  );
  t.mock.timers.tick(3 * 60_000);
  child.emit("close", 0);
  await assert.rejects(result, /statistics failed/);
});
