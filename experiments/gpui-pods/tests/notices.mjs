// Private review of the separate GPUI decisions. This omits application
// approvals except shared Apple evidence, and cannot authorize distribution.
import { extraction } from "../../../scripts/ci-tool.mjs";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, relative, sep } from "node:path";
import { verifyGrants } from "../../../scripts/verification.mjs";
import { scopes } from "../../../scripts/restrictions.mjs";
import { parse } from "smol-toml";
import {
  component,
  findings,
  previewNoticeFindings,
  loadAttributions,
  supplement,
} from "../../../scripts/supply.mjs";
import {
  cargoOptions,
  cwd,
  intakeApprovals,
  isAomInventoryOnly,
  registryId,
} from "./intake.mjs";

// Full text from the AOM reference release, checked by loadAttributions.
const aomPatentSHA256 =
  "eb1955a99d10bf2bbb37c375e7a61bdb560b76ab8590c1a45be6c2a20245146e";

const readPolicy = (path) =>
  JSON.parse(readFileSync(new URL("../../policy/" + path, cwd)));

export function decodeExtraNotice(id, name, bytes) {
  // The checked archive uses legacy typography in this one file.
  const encoding =
    id === "pkg:cargo/rav1e@0.8.1" && name === "PATENTS"
      ? "windows-1252"
      : "utf-8";
  return new TextDecoder(encoding, { fatal: true }).decode(bytes);
}

// Include contributor lists and notices named after individual assets.
// These can supplement a package license, never replace one.
function extraNotices(id, dir) {
  const parts = [];
  for (const entry of readdirSync(dir, {
    recursive: true,
    withFileTypes: true,
  })) {
    if (
      !entry.isFile() ||
      !/^(?:authors|credits|patents|unlicense|ofl)(?:\.(?:txt|md|rst))?$|[-._]licen[cs]e(?:\.(?:txt|md|rst))?$/i.test(
        entry.name,
      )
    )
      continue;
    const path = join(entry.parentPath, entry.name);
    const name = relative(dir, path).split(sep).join("/");
    const body = decodeExtraNotice(id, name, readFileSync(path));
    if (!body.trim()) throw Error("Empty attribution file " + name);
    parts.push(name + "\n" + body);
  }
  return parts.sort();
}

// Source labels for the approved project credits refer to the original
// archive, not Cargo's mutable extraction directory.
function checkProjectCredit(id, dir, manifest, credit) {
  if (!credit) return;
  const { attribution, source } = credit;
  const authors = "Package authors: " + manifest.authors?.join(", ");
  let expected;
  switch (source) {
    case "Cargo.toml (authors)":
      if (manifest.authors?.length) expected = authors;
      break;
    case "Cargo.toml (repository)":
      if (manifest.repository)
        expected = "Upstream project: " + manifest.repository;
      break;
    case "Cargo.toml (authors), README.md": {
      const url = attribution
        .split("\n")[1]
        ?.match(/^Upstream project: (https:\/\/\S+)$/)?.[1];
      const links = readFileSync(join(dir, "README.md"), "utf8").match(
        /https:\/\/[^\s"'<>()]+/g,
      );
      if (manifest.authors?.length && url && links?.includes(url))
        expected = authors + "\nUpstream project: " + url;
      break;
    }
    case ".reuse/dep5":
      expected = readFileSync(join(dir, source), "utf8")
        .split(/\r?\n/)
        .filter((line) => line.startsWith("Copyright: "))
        .join("\n");
      break;
    default:
      return;
  }
  if (expected !== attribution)
    throw Error("Archive credit mismatch for " + id);
}

// A slash in the manifest is insufficient. Verify the whole reviewed file
// and the explicit alternative in the locked archive.
export function checkArchiveChoice(id, approval, source) {
  const grant = source.replaceAll("// ", "").replace(/\s+/g, " ").toLowerCase();
  if (
    createHash("sha256").update(source).digest("hex") !==
      approval.choiceSHA256 ||
    !grant.includes("apache license") ||
    !grant.includes("mit license") ||
    !(
      grant.includes("licensed under either") ||
      (grant.includes("or the mit license") && grant.includes("at your option"))
    )
  )
    throw Error("Archive grant mismatch for " + id);
}

function archiveComponent(id, pkg, bytes, credit, approval) {
  // Read the same bytes we hashed, independently of Cargo's unpacked cache.
  if (createHash("sha256").update(bytes).digest("hex") !== pkg.checksum)
    throw Error("Archive checksum mismatch for " + id);
  const temp = mkdtempSync(join(tmpdir(), "gpui-notice-"));
  try {
    const name = pkg.name + "-" + pkg.version;
    // Keep drive letters out of archive arguments, including under Git Bash.
    const { command, cwd } = extraction(temp, name);
    execFileSync(command, ["-xzf", "-", name], { cwd, input: bytes });
    const dir = join(temp, name);
    const manifest = parse(
      readFileSync(join(dir, "Cargo.toml"), "utf8"),
    ).package;
    checkProjectCredit(id, dir, manifest, credit);
    if (credit?.revision) {
      const vcs = JSON.parse(
        readFileSync(join(dir, ".cargo_vcs_info.json"), "utf8"),
      );
      if (
        vcs.git?.dirty ||
        vcs.git?.sha1 !== credit.revision ||
        vcs.path_in_vcs !== credit.path
      )
        throw Error("Archive provenance mismatch for " + id);
    }
    if (id === "pkg:cargo/libfuzzer-sys@0.4.13") {
      const required = [
        "1a8f1058753f1ba890de984e48f0242a3a5c29a6a8f2ed9fd813f36985387e8d",
        "a9901f47a089da41e4690682d00ce4cedaa2baf41fedbe79beee366d43ac2461",
      ];
      if (
        required.some(
          (hash) => !credit?.documents?.some((d) => d.sha256 === hash),
        )
      )
        throw Error("Missing compiler-rt terms or credits for " + id);
    }
    if (approval.scope === "gpui-library" && pkg.name === "read-fonts") {
      for (const [table, count] of [
        ["aat", 3],
        ["feat", 1],
        ["ltag", 1],
        ["trak", 1],
      ]) {
        const code = readFileSync(
          join(dir, "src", "tables", table + ".rs"),
          "utf8",
        );
        const parts = code.split("#[cfg(test)]\nmod tests {");
        if (
          parts.length !== 2 ||
          parts[1].split("TrueType-Reference-Manual").length !== count + 1
        )
          throw Error(
            "Manual fixture exclusion changed for " + id + " in " + table,
          );
      }
      const required = [
        "6787208f83f659ccbc2223b2fde952ffa6f7e8aca62f1a8a2bf5bc51bb1b2383",
      ];
      if (pkg.version !== "0.37.0")
        required.push(
          "c85f2b0da9de3e0a96cb42594708d19f7696945bb185cfd98c262f8f2d6f3aa7",
        );
      if (
        required.some(
          (hash) => !credit?.documents?.some((d) => d.sha256 === hash),
        )
      )
        throw Error("Missing font library notices for " + id);
    }
    if (
      id === "pkg:cargo/winnow@0.7.15" &&
      !readFileSync(join(dir, "src/lib.rs"), "utf8").includes(
        '#[cfg(feature = "unstable-doc")]\npub mod _topic;',
      )
    )
      throw Error("Unverified winnow documentation exclusion");
    if (id === "pkg:cargo/gpui@0.3.0") {
      // The pinned archive refers to the unverified animation only from two examples.
      const refs = readdirSync(dir, { recursive: true })
        .filter(
          (n) =>
            n.endsWith(".rs") &&
            readFileSync(join(dir, n), "utf8").includes("black-cat-typing.gif"),
        )
        .map((n) => n.split(sep).join("/"))
        .sort();
      if (
        refs.join(",") !== "examples/gif_viewer.rs,examples/opacity.rs" ||
        !credit?.documents?.some(
          (d) =>
            d.sha256 ===
            "ad0cf28f3381ca9bb0bf101d127402d44c17bfa0991e1a00bff7ae6679e9dada",
        )
      )
        throw Error("Unverified GPUI exclusions or missing Terminal notice");
    }
    if (approval.choiceSource === "repository-root/LICENSE") {
      const vcs = JSON.parse(readFileSync(join(dir, ".cargo_vcs_info.json")));
      const revision = "93f414cd572b5c2781df93dbdc068ed13443d05a";
      const source =
        "https://raw.githubusercontent.com/nical/rust_debug/" +
        revision +
        "/LICENSE";
      const original = readFileSync(join(dir, "Cargo.toml.orig"));
      if (
        vcs.git?.sha1 !== revision ||
        vcs.git.dirty ||
        vcs.path_in_vcs !== "svg_fmt" ||
        createHash("sha256").update(original).digest("hex") !==
          "1ec9c98196c4e873d78f2e07c0803679266835efb6ecd223f0bc67a4ae39ed29" ||
        !credit?.documents?.some(
          (doc) =>
            doc.source === source && doc.sha256 === approval.choiceSHA256,
        )
      )
        throw Error("Repository grant mismatch for " + id);
    } else if (approval.choiceSource)
      checkArchiveChoice(
        id,
        approval,
        readFileSync(join(dir, approval.choiceSource), "utf8"),
      );
    const row = component(id, dir, pkg, () => manifest);
    row.extra = extraNotices(id, dir);
    for (const [path, lines] of Object.entries(credit?.sourceCredits ?? {})) {
      if (
        !/^src\/[\w-]+\.(?:rs|metal)$/.test(path) ||
        !Array.isArray(lines) ||
        !lines.length
      )
        throw Error("Invalid source credit for " + id);
      const source = readFileSync(join(dir, path), "utf8")
        .split(/\r?\n/)
        .map((line) => line.trim());
      if (
        lines.some((line) => !line.startsWith("// ") || !source.includes(line))
      )
        throw Error("Source credit mismatch for " + id);
      row.extra.push([path, ...lines].join("\n"));
    }
    return row;
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

export function previewRows({ packages, policy, catalog, archive }) {
  intakeApprovals(readPolicy("dependencies.json"), policy);
  const pending = new Set(Object.keys(policy.approvals));
  const credits = loadAttributions(catalog);
  for (const id of Object.keys(credits))
    if (!pending.has(id)) throw Error("Unknown preview credit " + id);
  const rows = [];
  for (const pkg of packages) {
    const id = registryId(pkg);
    if (!Object.hasOwn(policy.approvals, id)) continue;
    if (!pending.delete(id) || pkg.checksum !== policy.approvals[id].integrity)
      throw Error("Inconsistent preview lock entry " + id);
    if (
      isAomInventoryOnly(id) &&
      !credits[id]?.documents?.some((doc) => doc.sha256 === aomPatentSHA256)
    )
      throw Error("Missing AOM patent notice for " + id);
    const row = archiveComponent(
      id,
      pkg,
      archive(pkg),
      credits[id],
      policy.approvals[id],
    );
    // Catalog evidence may provide license text, never the declaration itself.
    if (row.license !== policy.approvals[id].license)
      throw Error("Archive declaration mismatch for " + id);
    supplement(row, credits[id]);
    if (row.notice && row.extra.length)
      row.notice = [row.notice, ...row.extra].join("\n");
    rows.push(row);
  }
  if (pending.size)
    throw Error("Missing preview entries " + [...pending].join(", "));
  const errors = previewNoticeFindings(
    rows,
    policy,
    new Date().toISOString().slice(0, 10),
  );
  if (errors.length) throw Error(errors.join("\n"));
  return rows;
}

export function previewNotices(input) {
  return previewRows(input)
    .map((row) => [row.id, row.license, row.attribution, row.notice].join("\n"))
    .join("\n\n");
}

function appleNotice(digests, records, row, status, credits = []) {
  const { id } = row;
  const body = [...credits, row.notice, ...row.extra].join("\n");
  const notice = [id, row.license, status, row.attribution, body].join("\n");
  if (digests) {
    if (digests.has(id)) throw Error("Duplicate Apple notice " + id);
    digests.set(
      id,
      createHash("sha256").update(notice.trimEnd()).digest("hex"),
    );
  }
  // Exclude the private hold explanation from the deliverable.
  if (records) records.set(id, { ...row, notice: body });
  return notice;
}

// Held declarations have no selected license and never enter the approvals map.
export function sdkHoldNotices({
  packages,
  catalog,
  archive,
  digests,
  records,
}) {
  const credits = loadAttributions(catalog);
  const pending = new Set(Object.keys(credits));
  const rows = [
    "SDK holds. Internal and direct DMG decisions are recorded separately.",
  ];
  for (const pkg of packages) {
    const id = registryId(pkg);
    const credit = credits[id];
    if (!credit) continue;
    if (
      !pending.delete(id) ||
      credit.integrity !== pkg.checksum ||
      !credit.hold?.trim() ||
      "selected" in credit ||
      !/^[a-f0-9]{40}$/.test(credit.revision) ||
      typeof credit.path !== "string" ||
      !["Cargo.toml (authors)", "Cargo.toml (repository)"].includes(
        credit.source,
      )
    )
      throw Error("Invalid SDK hold " + id);
    const row = archiveComponent(id, pkg, archive(pkg), credit, {});
    if (row.license !== credit.license || row.coverage)
      throw Error("Held declaration mismatch for " + id);
    supplement(row, credit);
    if (!row.notice?.trim() || !row.attribution?.trim() || row.coverage)
      throw Error("Incomplete held evidence for " + id);
    rows.push(
      appleNotice(
        digests,
        records,
        row,
        credit.hold,
        (credit.upstreamCredits ?? []).map(({ source, credit: line }) => {
          if (!line?.trim() || !source?.startsWith("https://"))
            throw Error("Invalid upstream credit for " + id);
          return line + "\n" + source;
        }),
      ),
    );
  }
  if (pending.size) throw Error("Missing SDK holds " + [...pending].join(", "));
  return rows.join("\n\n");
}

// The root policy pins the combined notice and attribution as well as the
// archive. Reconstruct them from the GPUI lock without trusting Cargo's source tree.
export function sharedAppleNotices({ packages, archive, digests, records }) {
  const credits = loadAttributions();
  const holds = readPolicy("apple-hold.json");
  const approvals = readPolicy("dependencies.json").approvals;
  const rows = [
    "Shared Apple evidence. Application restrictions remain in force.",
  ];
  const seen = new Set();
  for (const pkg of packages) {
    const id = registryId(pkg);
    if (!holds[id] && !(scopes.has(id) && id.startsWith("pkg:cargo/objc2-")))
      continue;
    const pin = holds[id] ?? approvals[id];
    const credit = credits[id];
    if (
      seen.has(id) ||
      !credit ||
      pin.integrity !== pkg.checksum ||
      credit.integrity !== pkg.checksum ||
      credit.license !== pin.license
    )
      throw Error("Inconsistent shared Apple evidence " + id);
    seen.add(id);
    const revision = pin.revision ?? pin.repositoryRevision;
    const row = archiveComponent(
      id,
      pkg,
      archive(pkg),
      {
        ...credit,
        revision,
        path:
          (pkg.name.startsWith("objc2-") && pkg.name !== "objc2-encode"
            ? "framework-crates/"
            : "crates/") + pkg.name,
      },
      {},
    );
    if (!revision || row.license !== pin.license || row.coverage)
      throw Error("Shared Apple declaration mismatch " + id);
    supplement(row, credit);
    const hash = (text) => createHash("sha256").update(text).digest("hex");
    if (
      row.coverage ||
      hash(row.notice) !== (pin.noticeSHA256 ?? pin.fullNoticeSHA256) ||
      hash(row.attribution) !== (pin.attributionSHA256 ?? pin.creditSHA256)
    )
      throw Error("Shared Apple notice mismatch " + id);
    rows.push(appleNotice(digests, records, row, scopes.get(id) ?? "held"));
  }
  return rows.join("\n\n");
}

export function noticeInputs(packages) {
  const cache = join(
    cargoOptions().env.CARGO_HOME,
    "registry/cache/index.crates.io-1949cf8c6b5b557f",
  );
  return {
    packages,
    archive: ({ name, version }) =>
      readFileSync(join(cache, name + "-" + version + ".crate")),
  };
}

export function appleNotices(input) {
  const digests = new Map();
  const records = new Map();
  const report =
    sharedAppleNotices({ ...input, digests, records }) +
    "\n\n" +
    sdkHoldNotices({
      ...input,
      catalog: readPolicy("gpui-intake/sdk-holds.json"),
      digests,
      records,
    });
  return { report, digests, records };
}

// Assemble only compiled records. Identifier-only metadata is accounted for
// separately and cannot cause an inactive source archive to be staged.
export { compiledNotices as compiledMacNotices };
export function compiledNotices(input, active) {
  const base = readPolicy("dependencies.json");
  const preview = readPolicy("gpui-intake/dependencies.json");
  const notices = new Map();
  const shared = [];
  const credits = loadAttributions();
  const rows = previewRows({
    ...input,
    policy: preview,
    catalog: readPolicy("gpui-intake/attributions.json"),
  });
  const apple = appleNotices(input);
  for (const row of rows) if (active.has(row.id)) notices.set(row.id, row);
  for (const [id, row] of apple.records)
    if (active.has(id)) notices.set(id, row);
  for (const pkg of input.packages) {
    const id = registryId(pkg);
    if (!active.has(id) || notices.has(id)) continue;
    const row = archiveComponent(id, pkg, input.archive(pkg), credits[id], {});
    supplement(row, credits[id]);
    if (row.notice && row.extra.length)
      row.notice = [row.notice, ...row.extra].join("\n");
    shared.push(row);
    notices.set(id, row);
  }
  verifyGrants(shared, base.approvals, cargoOptions().env.CARGO_HOME);
  const errors = findings(
    shared,
    [],
    base,
    new Date().toISOString().slice(0, 10),
    [],
  );
  if (errors.length) throw Error(errors.join("\n"));
  const compiled = [];
  for (const id of [...active.keys()].sort()) {
    const row = notices.get(id);
    if (
      !row ||
      row.integrity !== active.get(id) ||
      !row.notice?.trim() ||
      !row.attribution?.trim() ||
      row.coverage
    )
      throw Error("Incomplete compiled notice " + id);
    const decision = preview.approvals[id] ?? base.approvals[id];
    const body = [
      id,
      row.license,
      ...(decision?.treatment === "retain-both"
        ? ["Distribution obligations: Apache-2.0 AND MIT"]
        : []),
      row.attribution,
      row.notice,
    ].join("\n");
    compiled.push({ id, license: row.license, integrity: row.integrity, body });
  }
  return { compiled, digests: apple.digests };
}

if (import.meta.main) {
  const input = noticeInputs(
    parse(readFileSync(new URL("Cargo.lock", cwd), "utf8")).package,
  );
  const report =
    previewNotices({
      ...input,
      policy: readPolicy("gpui-intake/dependencies.json"),
      catalog: readPolicy("gpui-intake/attributions.json"),
    }) +
    "\n\n" +
    appleNotices(input).report;
  mkdirSync("target", { recursive: true });
  const output = "target/gpui-preview-notices.txt";
  const stage = mkdtempSync("target/gpui-report-");
  try {
    const file = join(stage, "notices.txt");
    writeFileSync(
      file,
      "GPUI preview decisions and SDK holds. Private review. Incomplete for distribution.\n\n" +
        report +
        "\n",
      { encoding: "utf8", mode: 0o600 },
    );
    renameSync(file, output);
    console.log("Wrote " + output);
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}
