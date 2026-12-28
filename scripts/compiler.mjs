import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const targets = {
  desktop: ["aarch64-apple-darwin", "x86_64-pc-windows-msvc"],
  "windows-gpui": ["x86_64-pc-windows-msvc"],
  server: ["aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"],
  wasm: ["wasm32-unknown-unknown"],
};
export const gpuiFeatures = [
  "live",
  "pod-files",
  "pod-shells",
  "port-forwards",
  "volume-browser",
  "workload-actions",
  "yaml-edits",
];
// Third-party declarations only. Activation requires a separate source review.
const inventorySelections = new Map([
  ["pkg:cargo/dwrote@0.11.5", "MPL-2.0"],
  ["pkg:cargo/freetype-sys@0.20.1", "MIT"],
  ["pkg:cargo/gl_generator@0.14.0", "Apache-2.0"],
  ["pkg:cargo/khronos-egl@6.0.0", "Apache-2.0"],
  ["pkg:cargo/khronos_api@3.1.0", "Apache-2.0"],
  ["pkg:cargo/libfuzzer-sys@0.4.13", "MIT AND NCSA"],
  ["pkg:cargo/nom@8.0.0", "MIT"],
  ["pkg:cargo/ntapi@0.4.3", "MIT"],
  ["pkg:cargo/smol@2.0.2", "MIT"],
  ["pkg:cargo/sysinfo@0.31.4", "MIT"],
  ["pkg:cargo/tauri-winrt-notification@0.8.1", "MIT"],
  ["pkg:cargo/zbus@6.7.0", "MIT"],
  ["pkg:cargo/zgvariant@2.0.0", "MIT"],
]);
export function inventorySelection(id) {
  return inventorySelections.get(id);
}

// These GPUI decisions cover inventory only. An active build or runtime
// edge needs a separate review of the patent terms before use.
const aomInventoryOnly = new Set([
  "pkg:cargo/av1-grain@0.2.5",
  "pkg:cargo/av-scenechange@0.14.1",
  "pkg:cargo/rav1e@0.8.1",
  "pkg:cargo/v_frame@0.3.9",
]);

export function isAomInventoryOnly(id) {
  return aomInventoryOnly.has(id);
}

// The notification wrapper imports SDK headers at build time. Its
// third-party source review covers the inactive archive only.
export function isPreviewInventoryOnly(id) {
  return (
    !!inventorySelection(id) ||
    isAomInventoryOnly(id) ||
    id === "pkg:cargo/mac-notification-sys@0.6.16"
  );
}

export function matchesLibraryFeatures(id, line) {
  const expected =
    id.slice(10).replace("@", " v") + " features=" + libraryRule(id).features;
  return line === expected || line === expected + " (*)";
}

export function checkInventoryEdges(graph) {
  const lines = graph.trim().split(/\r?\n/);
  if (!lines[0].startsWith("gpui-pods v"))
    throw Error("Unexpected GPUI build graph");
  for (const line of lines) {
    const [name, version] = line.split(" ", 2);
    if (!version?.startsWith("v")) throw Error("Invalid GPUI build graph");
    const id = "pkg:cargo/" + name + "@" + encodeURIComponent(version.slice(1));
    if (isPreviewInventoryOnly(id))
      throw Error("Inventory-only dependency in build graph: " + id);
    if (libraryRule(id) && !matchesLibraryFeatures(id, line))
      throw Error("Outside approved library scope for " + id);
  }
}

// Exact preview scopes. A package upgrade or feature change needs a new review.
const libraryRules = new Map([
  [
    "pkg:cargo/gpui@0.3.0",
    {
      integrity:
        "92c8921628e3982138048a3f759d156040a440ca299c99977a8472e4c311035c",
      license: "Apache-2.0",
      selected: "Apache-2.0",
      features: "default,font-kit,wayland,windows-manifest,x11",
      buildScript: true,
    },
  ],
  [
    "pkg:cargo/read-fonts@0.41.0",
    {
      integrity:
        "046a7d674daf459825b32f5062056d6882db0d2f5a479fbd76ccfc870ac18709",
      license: "MIT OR Apache-2.0",
      selected: "MIT",
      features: "experimental_font_api,std",
    },
  ],
  [
    "pkg:cargo/read-fonts@0.37.0",
    {
      integrity:
        "7b634fabf032fab15307ffd272149b622260f55974d9fad689292a5d33df02e5",
      license: "MIT OR Apache-2.0",
      selected: "MIT",
      features: "libm,std",
    },
  ],
  [
    "pkg:cargo/read-fonts@0.47.0",
    {
      integrity:
        "a39d2f8f681030a7bcbbcf3e8568775ac2393afd51401a2e2133ee89e3953897",
      license: "MIT OR Apache-2.0",
      selected: "MIT",
      features: "std",
    },
  ],
  [
    "pkg:cargo/winnow@0.7.15",
    {
      license: "MIT",
      selected: "MIT",
      features: "alloc,default,std",
      integrity:
        "df79d97927682d2fd8adb29682d1140b343be4ac0f08fd68b7765d9c059d3945",
    },
  ],
]);
export function libraryRule(id) {
  return libraryRules.get(id);
}

export function checkLibraryUnit(id, message) {
  const rule = libraryRule(id);
  if (!rule) return;
  const [kind] = message.target.kind;
  if (
    message.profile?.test !== false ||
    message.target.kind.length !== 1 ||
    !(kind === "lib" || (kind === "custom-build" && rule.buildScript)) ||
    !Array.isArray(message.features) ||
    message.features.join(",") !== rule.features
  )
    throw Error("Outside approved library scope for " + id);
}

export function checkLibraryBuild(log) {
  const libraries = new Set();
  for (const line of log.trim().split(/\r?\n/)) {
    const message = JSON.parse(line);
    if (message.reason !== "compiler-artifact") continue;
    const [source, key] = message.package_id.split("#");
    const id = "pkg:cargo/" + key;
    if (isPreviewInventoryOnly(id))
      throw Error("Inventory-only compiler artifact: " + id);
    if (!libraryRule(id)) continue;
    if (source !== "registry+https://github.com/rust-lang/crates.io-index")
      throw Error("Unexpected source for " + id);
    checkLibraryUnit(id, message);
    if (message.target.kind[0] === "lib") libraries.add(id);
  }
  if (!libraries.has("pkg:cargo/gpui@0.3.0"))
    throw Error("Missing reviewed GPUI library");
}

const gpuiBuild = (kind) => kind === "wasm" || kind === "windows-gpui";
const lockfile = (kind) =>
  gpuiBuild(kind) ? "experiments/gpui-pods/Cargo.lock" : "Cargo.lock";
const appName = (kind) => (gpuiBuild(kind) ? "gpui-pods" : "kubecmdr-" + kind);

const restricted = new Set([
  "dbus",
  "libdbus-sys",
  ...[
    "cloud-kit",
    "core-data",
    "core-image",
    "core-location",
    "core-text",
    "ui-kit",
    "user-notifications",
    "core-graphics",
    "io-surface",
  ].map((s) => "objc2-" + s),
]);
function requireEvidence(ok, reason) {
  if (!ok) throw Error("Compiler evidence: " + reason);
}

export function verifyCompiler(evidence, kind, binarySha256) {
  const { target, features, units, lockSHA256, sha256 } = evidence;
  requireEvidence(
    targets[kind]?.includes(target) && evidence.kind === kind,
    "unsupported target",
  );
  requireEvidence(
    sha(readFileSync(lockfile(kind))) === lockSHA256,
    "wrong lockfile",
  );
  requireEvidence(
    /^[a-f0-9]{64}$/.test(sha256) && sha256 === binarySha256,
    "wrong binary",
  );
  requireEvidence(Array.isArray(units) && units.length, "missing artifacts");
  const expected =
    kind === "desktop"
      ? ["custom-protocol"]
      : gpuiBuild(kind)
        ? gpuiFeatures
        : [];
  requireEvidence(
    JSON.stringify(features) === JSON.stringify(expected),
    "unexpected root features",
  );
  const roots = units.filter(
    (u) => u.name === appName(kind) && u.kind === "bin",
  );
  requireEvidence(
    roots.length === 1 &&
      JSON.stringify(roots[0].features) === JSON.stringify(features),
    "wrong Cargo root",
  );
  for (const u of units) {
    requireEvidence(
      typeof u.name === "string" &&
        u.name &&
        typeof u.version === "string" &&
        u.version &&
        typeof u.kind === "string" &&
        u.kind &&
        Array.isArray(u.features) &&
        u.features.every((x) => typeof x === "string"),
      "invalid unit",
    );
    if (kind === "windows-gpui")
      requireEvidence(
        (u.kind !== "bin" || u.name === "gpui-pods") &&
          !["tauri", "kubecmdr-desktop"].includes(u.name),
        "unexpected Windows program",
      );
    if (gpuiBuild(kind)) {
      const id = "pkg:cargo/" + u.name + "@" + encodeURIComponent(u.version);
      requireEvidence(!isPreviewInventoryOnly(id), "inventory-only unit " + id);
      const rule = libraryRule(id);
      if (rule)
        requireEvidence(
          (u.kind === "lib" ||
            (u.kind === "custom-build" && rule.buildScript)) &&
            u.features.join(",") === rule.features,
          "unreviewed GPUI library " + id,
        );
    }
    requireEvidence(
      !restricted.has(u.name.replaceAll("_", "-")),
      "restricted unit " + u.name,
    );
  }
  const required = {
    desktop: ["tauri", "kubecmdr-core"],
    "windows-gpui": [
      "gpui",
      "gpui_platform_windows",
      "kubecmdr-core",
      "kubecmdr-engine",
      "kubecmdr-model",
    ],
    server: ["kubecmdr-core", "kubecmdr-engine"],
    wasm: ["wasm-bindgen", "kubecmdr-model", "gpui", "gpui_platform_web"],
  };
  for (const name of required[kind])
    requireEvidence(
      units.some((u) => u.name === name && u.kind === "lib"),
      "missing " + name,
    );
}

export function verifyEmbeddedWasm(bytes, server, wasm) {
  verifyCompiler(server, "server", sha(bytes));
  const { offset, size, sha256 } = server.wasm;
  requireEvidence(
    Number.isSafeInteger(offset) &&
      offset >= 0 &&
      Number.isSafeInteger(size) &&
      size > 8 &&
      offset + size <= bytes.length,
    "invalid embedded module range",
  );
  const module = bytes.subarray(offset, offset + size);
  requireEvidence(
    module.readUInt32LE(0) === 0x6d736100 && sha(module) === sha256,
    "embedded module mismatch",
  );
  verifyCompiler(wasm, "wasm", sha256);
}

function parse(log, kind, target) {
  const messages = log
    .trim()
    .split(/\r?\n/)
    .map((line) => JSON.parse(line));
  const end = messages.pop();
  requireEvidence(
    end?.reason === "build-finished" &&
      end.success === true &&
      !messages.some((m) => m.reason === "build-finished"),
    "incomplete build",
  );
  const units = [];
  let product;
  for (const m of messages) {
    if (m.reason !== "compiler-artifact") continue;
    // Cargo omits the package name when it matches the path basename.
    const [path, id] = m.package_id.split("#");
    const [name, version] = id.includes("@")
      ? id.split("@")
      : [path.split("/").at(-1), id];
    const unit = {
      name,
      version,
      kind: m.target.kind[0],
      features: m.features,
    };
    units.push(unit);
    if (name === appName(kind) && unit.kind === "bin") {
      requireEvidence(
        m.profile.opt_level === (kind === "wasm" ? "2" : "3") &&
          !m.profile.test &&
          m.package_id.startsWith("path+file:") &&
          m.target.name === (kind === "wasm" ? "kubecmdr-gpui" : name),
        "unexpected output",
      );
      const filename =
        kind === "wasm"
          ? m.filenames.find((n) => n.endsWith(".wasm"))
          : m.executable;
      requireEvidence(
        filename &&
          m.filenames.includes(filename) &&
          filename.replaceAll("\\", "/").includes("/release/"),
        "missing product",
      );
      product = { filename, features: m.features };
    }
  }
  requireEvidence(product, "root artifact missing");
  const { filename, features } = product;
  const bytes = readFileSync(filename);
  const evidence = {
    kind,
    target,
    features,
    units,
    lockSHA256: sha(readFileSync(join(root, lockfile(kind)))),
    sha256: sha(bytes),
  };
  return { bytes, evidence };
}

function write(file, evidence) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify(evidence) + "\n");
}

export function captureWasm(log, out) {
  const { evidence } = parse(log, "wasm", targets.wasm[0]);
  evidence.sha256 = sha(readFileSync("dist/gpui/assets/gpui-pods_bg.wasm"));
  verifyCompiler(evidence, "wasm", evidence.sha256);
  write(out, evidence);
}

function captureServer() {
  const target = readFileSync("server-host.txt", "utf8").match(
    /^host: (.+)$/m,
  )[1];
  const { bytes, evidence } = parse(
    readFileSync("server.jsonl", "utf8"),
    "server",
    target,
  );
  const dir = "dist/gpui/assets";
  const files = readdirSync(dir).filter((name) => name.endsWith(".wasm"));
  requireEvidence(
    files.length === 1 && files[0] === "gpui-pods_bg.wasm",
    "expected one GPUI WASM module",
  );
  const module = readFileSync(join(dir, files[0]));
  evidence.wasm = {
    offset: bytes.indexOf(module),
    size: module.length,
    sha256: sha(module),
  };
  verifyEmbeddedWasm(
    bytes,
    evidence,
    JSON.parse(readFileSync("target/wasm-evidence.json")),
  );
  write("target/server-evidence.json", evidence);
}

// Tauri renames the executable, patches its bundle marker and signs it.
// Compare the executable code section across packaging, then bind the
// evidence to the entire final binary (including the signature).
export { code as executableCodeHash };
function code(bytes, target) {
  if (target === targets.desktop[1]) {
    const pe = bytes.readUInt32LE(60);
    requireEvidence(
      bytes.readUInt32LE(pe) === 0x4550 &&
        bytes.readUInt16LE(pe + 4) === 0x8664,
      "expected x64 PE",
    );
    const start = pe + 24 + bytes.readUInt16LE(pe + 20);
    for (let i = 0; i < bytes.readUInt16LE(pe + 6); i++) {
      const section = start + i * 40;
      if (bytes.toString("ascii", section, section + 6) === ".text\0") {
        const size = bytes.readUInt32LE(section + 16),
          offset = bytes.readUInt32LE(section + 20);
        requireEvidence(
          size && offset + size <= bytes.length,
          "invalid PE code",
        );
        return sha(bytes.subarray(offset, offset + size));
      }
    }
  } else {
    requireEvidence(
      bytes.readUInt32LE(0) === 0xfeedfacf &&
        bytes.readUInt32LE(4) === 0x100000c,
      "expected arm64 Mach-O",
    );
    let pos = 32;
    for (let i = 0; i < bytes.readUInt32LE(16); i++) {
      if (bytes.readUInt32LE(pos) === 0x19) {
        for (let j = 0; j < bytes.readUInt32LE(pos + 64); j++) {
          const s = pos + 72 + j * 80;
          if (bytes.toString("ascii", s, s + 7) === "__text\0") {
            const size = Number(bytes.readBigUInt64LE(s + 40)),
              offset = bytes.readUInt32LE(s + 48);
            requireEvidence(
              size && offset + size <= bytes.length,
              "invalid Mach-O code",
            );
            return sha(bytes.subarray(offset, offset + size));
          }
        }
      }
      pos += bytes.readUInt32LE(pos + 4);
    }
  }
  throw Error("Missing code section");
}

function runner(args) {
  if (args[0] !== "build") {
    execFileSync("cargo", args, { stdio: "inherit" });
    return;
  }
  const target = execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(
    /^host: (.+)$/m,
  )[1];
  const log = execFileSync(
    "cargo",
    [
      "auditable",
      ...args,
      "--features",
      "custom-protocol",
      "--message-format=json-render-diagnostics",
    ],
    {
      stdio: ["inherit", "pipe", "inherit"],
      encoding: "utf8",
      maxBuffer: 128 * 1024 * 1024,
    },
  );
  const { bytes, evidence } = parse(log, "desktop", target);
  process.chdir(root);
  verifyCompiler(evidence, "desktop", evidence.sha256);
  evidence.code = code(bytes, target);
  write(
    join(
      process.env.CARGO_TARGET_DIR || "target",
      "compiler/desktop-build.json",
    ),
    evidence,
  );
}

function finish(binary) {
  const dir = join(process.env.CARGO_TARGET_DIR || "target", "compiler");
  const evidence = JSON.parse(readFileSync(join(dir, "desktop-build.json")));
  const bytes = readFileSync(binary);
  requireEvidence(
    code(bytes, evidence.target) === evidence.code,
    "packaged program differs from Cargo build",
  );
  evidence.sha256 = sha(bytes);
  verifyCompiler(evidence, "desktop", evidence.sha256);
  write(join(dir, "desktop.json"), evidence);
}

if (import.meta.main) {
  const [mode, ...args] = process.argv.slice(2);
  if (mode === "runner") runner(args);
  else if (mode === "finish") finish(args[0]);
  else if (mode === "server") captureServer();
  else throw Error("Expected runner, finish or server");
}
