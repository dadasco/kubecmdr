import { once } from "node:events";
import { execFileSync, spawn } from "node:child_process";

function requirePassed(output, names) {
  const lines = new Set(output.split(/\r?\n/));
  for (const name of names) {
    if (!lines.has("test " + name + " ... ok"))
      throw Error("Missing successful native test: " + name);
  }
}

export function verifyResults(output) {
  requirePassed(output, [
    "oidc_hosts_desktop",
    "oidc_hosts_two_tabs",
    "oidc_hosts_revocation_closes_live_and_verifying_shells",
    "oidc_hosts_profiles_do_not_share_private_rotations",
  ]);
}

// Both PR platforms run the connected client. Versioned builds run the full
// suite separately before their broader host tests.
export function gpuiSuites(mode, privateStore) {
  if (mode !== undefined || privateStore) return [];
  const cargo = [
    "test",
    "--locked",
    "--manifest-path",
    "experiments/gpui-pods/Cargo.toml",
  ];
  const output = ["--", "--format", "pretty", "--color", "never"];
  const core = [
    "adapter::isolated_desktop_profile_and_read_boundary",
    "adapter::desktop_profile_discovers_lists_and_watches_pods",
    "adapter::desktop_profile_import_cancel_and_forget",
    "adapter::desktop_recovery_checks_the_selected_binding_and_attempt",
  ];
  return [
    {
      args: [
        ...cargo,
        "--features",
        "live",
        "--bin",
        "kubecmdr-gpui",
        ...output,
      ],
      verify: (text) => requirePassed(text, core),
    },
    {
      args: [...cargo, "--all-features", ...output],
      verify: (text) =>
        requirePassed(text, [
          ...core,
          "adapter::desktop_forward_round_trip",
          "adapter::desktop_pty_round_trip",
          "adapter::desktop_volume_browser_uses_one_helper_and_cleans_up",
        ]),
    },
  ];
}

// Keep the package selection stable between regular and ignored tests.
// A narrower selection can change feature resolution and rebuild dependencies.
export function testArgs(mode, privateStore = false) {
  const packages = ["local", "desktop", "server"];
  if (mode === "--windows")
    packages.push("engine", "cluster", "google", "core");
  else if (mode !== undefined && mode !== "--workspace")
    throw Error("Unknown native test suite");
  const selection =
    mode === "--workspace"
      ? ["--workspace"]
      : packages.flatMap((name) => ["-p", "kubecmdr-" + name]);
  const args = ["test", "--locked", "--no-fail-fast", ...selection];
  if (privateStore)
    return [
      ...args,
      "--lib",
      "private_native_round_trip",
      "--",
      "--ignored",
      "--format",
      "pretty",
      "--color",
      "never",
    ];
  if (!mode) args.push("--lib", "--tests");
  return [...args, "--", "--format", "pretty", "--color", "never"];
}

export function verifyPrivateStore(output) {
  if (
    !/^test oidc::private::private_native_round_trip \.\.\. ok\r?$/m.test(
      output,
    )
  )
    throw Error("Missing private store test");
}

export function runGpuiInputChecks(mode, privateStore, run = execFileSync) {
  if (mode !== undefined || privateStore) return;
  run(process.execPath, ["--test", "scripts/gpui-ci.test.mjs"], {
    stdio: "inherit",
  });
}

// Keep the fixture in the two native checks. The merge verifier requires
// exactly six checks, and private-store is a second pass in the same job.
export function runPodsReplay(platform, privateStore, run = execFileSync) {
  if (privateStore || !["darwin", "win32"].includes(platform)) return;
  const options = { cwd: "experiments/gpui-pods", stdio: "inherit" };
  run(process.execPath, ["--test", "tests/native-replay.test.mjs"], options);
  run(process.execPath, ["tests/benchmark.mjs"], options);
  run(
    "cargo",
    ["build", "--locked", "--release", "--bin", "gpui-pods"],
    options,
  );
  run("cargo", ["test", "--locked", "--release"], options);
  run(process.execPath, ["tests/native-replay.mjs"], options);
}

// The package build clears RUSTC_WRAPPER and can exceed sccache's ten-minute
// idle timeout. Ask the existing server for statistics while PowerShell runs.
// Keep shutdown and its exit status in the native workflow.
export async function runUncachedPackage(
  command,
  args,
  options,
  launch = spawn,
  read = execFileSync,
) {
  const child = launch(command, args, options);
  let failure;
  const timer = setInterval(() => {
    try {
      read("sccache", ["--show-stats"], { timeout: 15_000, stdio: "ignore" });
    } catch (error) {
      failure ??= error;
    }
  }, 3 * 60_000);
  try {
    const [status] = await once(child, "close");
    if (status !== 0) throw Error("Windows package rehearsal failed");
    if (failure) throw failure;
  } finally {
    clearInterval(timer);
  }
}

// Exercise the actual NSIS payload once on the disposable hosted Windows runner.
// Local development and the private credential-store pass never install software.
export function runWindowsPackaging(
  platform,
  mode,
  privateStore,
  env,
  run = runUncachedPackage,
) {
  if (
    platform !== "win32" ||
    mode !== undefined ||
    privateStore ||
    env.GITHUB_ACTIONS !== "true" ||
    env.GITHUB_EVENT_NAME !== "pull_request" ||
    env.RUNNER_ENVIRONMENT !== "github-hosted"
  )
    return;
  return run(
    "pwsh",
    ["-NoProfile", "-File", "scripts/test-windows-package.ps1"],
    {
      stdio: "inherit",
    },
  );
}

async function runTests({ args, verify }) {
  console.log("cargo", ...args);
  const result = spawn("cargo", args, {
    stdio: ["ignore", "pipe", "inherit"],
  });
  const closed = new Promise((resolve, reject) => {
    result.once("error", reject);
    result.once("close", resolve);
  });
  let output = "";
  result.stdout.setEncoding("utf8");
  result.stdout.on("data", (chunk) => {
    process.stdout.write(chunk);
    output += chunk;
  });
  const status = await closed;
  if (status !== 0) throw Error("Native suite failed");
  verify(output);
}

if (import.meta.main) {
  const [mode] = process.argv
    .slice(2)
    .filter((arg) => arg !== "--private-store");
  const privateStore = process.argv.includes("--private-store");
  const args = testArgs(mode, privateStore);
  runGpuiInputChecks(mode, privateStore);
  await runWindowsPackaging(process.platform, mode, privateStore, process.env);
  runPodsReplay(process.platform, privateStore);
  for (const suite of gpuiSuites(mode, privateStore)) await runTests(suite);
  await runTests({
    args,
    verify: privateStore ? verifyPrivateStore : verifyResults,
  });
}
