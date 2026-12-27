import { bindRuntime } from "./verification.mjs";
import { createHash } from "node:crypto";
import test from "node:test";
import assert from "node:assert/strict";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { parse } from "smol-toml";
import {
  component,
  consolidate,
  findings,
  inventoryFromLocks,
  vendoredInventory,
  artworkSource,
  loadAttributions,
  supplement,
  isDistribution,
  reconcile,
} from "./supply.mjs";

const today = "2026-12-12";
const id = "pkg:npm/sample@1.2.3";
const sample = {
  id,
  license: "MIT",
  integrity: "sha512-test",
  notice: "Copyright Example\nPermission is hereby granted...",
  attribution: "Example",
};
const approval = {
  license: "MIT",
  integrity: sample.integrity,
  selected: "MIT",
};
const policy = {
  reviewedBy: "reviewer",
  reviewedOn: today,
  allowed: ["MIT"],
  approvals: { [id]: approval },
  exceptions: [],
};
const high = { id, finding: "CVE-123", severity: "High" };
const exception = {
  ...high,
  owner: "owner",
  reason: "unreachable",
  approvedBy: "maintainer",
  expires: "2026-12-13",
};
const check = (item = {}, advisory = [], overrides = {}) =>
  findings(
    [{ ...sample, ...item }],
    advisory,
    { ...policy, ...overrides },
    today,
  );
test("vendored assets require both verified bytes and a reviewed runtime source", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "vendored-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "icons.json"), "icons");
  const asset = {
    id,
    path: "icons.json",
    changes: "static SVGs",
    digest: createHash("sha256").update("icons").digest("hex"),
  };
  const rows = (patch, source = [sample]) =>
    vendoredInventory(
      [{ ...asset, ...patch }],
      source.map((row) => ({ npmDev: false, ...row })),
      dir,
    );
  assert.deepEqual(findings(rows({}), [], policy, today), []);
  for (const invalid of [
    rows({ digest: "wrong" }),
    rows({ changes: " " }),
    rows({ path: "../icons.json" }),
    rows({}, []),
    rows({}, [{ ...sample, npmDev: true }]),
    rows({}, [{ ...sample, coverage: "unverified" }]),
    rows({}, [{ ...sample, integrity: "wrong" }]),
    rows({}, [{ ...sample, notice: "" }]),
  ]) {
    assert.ok(findings(invalid, [], policy, today).length);
  }
  writeFileSync(join(dir, "icons.json"), "changed");
  assert.ok(findings(rows({}), [], policy, today).length);
});

test("reviewed package passes with lower severity", () =>
  assert.deepEqual(check({}, [{ ...high, severity: "Medium" }]), []));
for (const license of ["", "UNKNOWN", "GPL-3.0-only", "MIT OR GPL-3.0-only"])
  test("blocks license " + license, () => assert.ok(check({ license }).length));
test("allowlist needs review", () =>
  assert.ok(check({}, [], { reviewedBy: null }).length));
test("missing texts and attribution block", () => {
  assert.ok(check({ notice: " " }).length);
  assert.ok(check({ attribution: "" }).length);
});
test("unavailable scanner and incomplete coverage block", () => {
  assert.ok(check({}, null).length);
  assert.ok(findings([], [], policy, today).length);
  assert.ok(check({ coverage: "version mismatch" }).length);
  assert.ok(check({}, [{ ...high, id: "pkg:cargo/extra@1" }]).length);
});
for (const severity of ["High", "Critical", "unknown"])
  test("blocks " + severity, () =>
    assert.ok(check({}, [{ ...high, severity }]).length),
  );
test("only approved, dated and precisely scoped exceptions apply", () => {
  const attempt = (delta) =>
    check({}, [high], { exceptions: [{ ...exception, ...delta }] });
  assert.deepEqual(attempt({}), []);
  for (const delta of [
    { approvedBy: "" },
    { owner: "" },
    { reason: "" },
    { id: "pkg:npm/sample@1.2.4" },
    { finding: "OTHER" },
    { expires: today },
    { expires: "2027-02-31" },
  ])
    assert.ok(attempt(delta).length);
});
test("the two Cargo locks contribute each registry archive exactly once", () => {
  const versions = new Map();
  for (const path of ["Cargo.lock", "experiments/gpui-pods/Cargo.lock"]) {
    for (const pkg of parse(readFileSync(path, "utf8")).package) {
      if (!pkg.source) continue;
      const id =
        "pkg:cargo/" + pkg.name + "@" + encodeURIComponent(pkg.version);
      if (versions.has(id)) assert.equal(versions.get(id), pkg.checksum);
      versions.set(id, pkg.checksum);
    }
  }
  const cargo = inventoryFromLocks().filter((row) =>
    row.id.startsWith("pkg:cargo/"),
  );
  assert.equal(cargo.length, versions.size);
  assert.deepEqual(
    new Map(cargo.map((row) => [row.id, row.integrity])),
    versions,
  );
  assert.ok(versions.has("pkg:cargo/gpui@0.3.0"));
});

test("npm and Cargo contribute packages even if files are unavailable", () => {
  const rows = inventoryFromLocks();
  assert.ok(
    rows.some((row) => row.id === "pkg:cargo/serde_yaml@0.9.34%2Bdeprecated"),
  );
  assert.ok(rows.every((row) => !row.id.includes("+")));
  for (const ecosystem of ["npm", "cargo"])
    assert.ok(rows.some((row) => row.id.startsWith("pkg:" + ecosystem + "/")));
  assert.ok(
    rows.some(
      (row) =>
        row.id.startsWith("pkg:npm/typescript@") &&
        row.notice.includes("Copyright"),
    ),
  );
});
test("missing optional platform packages require integrity-bound evidence", () => {
  const row = inventoryFromLocks().find(
    (r) => r.id.startsWith("pkg:npm/") && r.coverage,
  );
  if (!row) return;
  assert.ok(row.integrity);
  const withEvidence = (integrity) =>
    inventoryFromLocks({
      [row.id]: {
        integrity,
        license: row.license,
        notice: "text",
        attribution: "holder",
      },
    }).find((r) => r.id === row.id);
  assert.ok(withEvidence("other").coverage);
  assert.equal(withEvidence(row.integrity).coverage, undefined);
});
test("empty scans and unmatched artifact packages require evidence", () => {
  assert.throws(() => reconcile([], [sample]));
  assert.deepEqual(reconcile([{ purl: id }], [sample]), [sample]);
  const [extra] = reconcile(
    [{ purl: "pkg:deb/debian/libc6@1", name: "libc6", version: "1" }],
    [sample],
  );
  assert.ok(findings([extra], [], policy, today).length);
});
test("OS or JS results alone do not prove Rust binary coverage", () => {
  assert.throws(() => reconcile([{ purl: id }], [sample], "desktop"), /Rust/);
  const rust = { ...sample, id: "pkg:cargo/test@1.2.3" };
  const audited = (purl, path) => ({
    purl,
    properties: [
      {
        name: "syft:package:foundBy",
        value: "cargo-auditable-binary-cataloger",
      },
      { name: "syft:location:0:path", value: path },
    ],
  });
  const root = (crate) =>
    "pkg:cargo/" +
    crate +
    "@" +
    parse(readFileSync("Cargo.lock", "utf8")).package.find(
      (p) => p.name === crate,
    ).version;
  for (const [platform, path] of [
    ["darwin", "/Contents/MacOS/kubecmdr-desktop"],
    ["win32", "/portable/kubecmdr.exe"],
  ]) {
    const legacy = audited(root("kubecmdr-desktop"), path);
    const app =
      platform === "win32"
        ? audited("pkg:cargo/gpui-pods@0.1.0", path)
        : legacy;
    const dep = audited(rust.id, path);
    const helper = audited(rust.id, "/helper");
    if (platform === "win32")
      assert.throws(
        () => reconcile([legacy, app, dep], [rust], "desktop", platform),
        /legacy/,
      );
    if (platform === "win32")
      assert.throws(
        () => reconcile([legacy, dep], [rust], "desktop", platform),
        /Rust/,
      );
    assert.throws(
      () =>
        reconcile(
          [helper, { type: "file", name: path }],
          [rust],
          "desktop",
          platform,
        ),
      /Rust/,
    );
    assert.throws(
      () => reconcile([app, helper], [rust], "desktop", platform),
      /Rust/,
    );
    assert.deepEqual(reconcile([app, dep], [rust], "desktop", platform), [
      rust,
    ]);
  }
  const server = audited(root("kubecmdr-server"), "/kubecmdr-server");
  assert.throws(
    () =>
      reconcile(
        [server, audited(rust.id, "/kubecmdr-server")],
        [rust],
        "hosted",
      ),
    /OS/,
  );
  assert.throws(
    () =>
      reconcile(
        [
          server,
          audited(rust.id, "/helper"),
          { purl: "pkg:deb/debian/base@1" },
        ],
        [rust],
        "hosted",
      ),
    /Rust/,
  );
});
test("duplicate package URLs must agree on integrity and license", () => {
  const first = { ...sample, integrity: "sha512-first" };
  for (const delta of [{ integrity: "sha512-other" }, { license: "ISC" }]) {
    const rows = [first, { ...first, ...delta }];
    assert.ok(
      findings(rows, [], { ...policy, allowed: ["MIT", "ISC"] }, today).length,
    );
  }
});
test("duplicate identities retain every distinct notice", () => {
  const merged = consolidate([
    sample,
    { ...sample, notice: "More terms", attribution: "Additional holder" },
  ]);
  assert.equal(merged.length, 1);
  assert.ok(merged[0].notice.includes(sample.notice));
  assert.ok(merged[0].notice.includes("More terms"));
  assert.ok(merged[0].attribution.includes("Additional holder"));
});
test("a generic copyright reference or a NOTICE alone cannot satisfy license review", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "notice-test-"));
  t.after(() => rmSync(dir, { recursive: true }));
  const pkg = {
    name: "sample",
    version: "1.2.3",
    license: "MIT",
    author: "Publisher",
    checksum: sample.integrity,
  };
  const inspect = () => component(id, dir, pkg, () => pkg);
  writeFileSync(
    join(dir, "LICENSE"),
    "The above copyright notice shall be included.",
  );
  assert.ok(findings([inspect()], [], policy, today).length);
  writeFileSync(join(dir, "LICENSE"), " ");
  writeFileSync(join(dir, "NOTICE"), "Copyright 2024 Example Org");
  assert.ok(findings([inspect()], [], policy, today).length);
  writeFileSync(join(dir, "LICENSE"), "Permission granted");
  assert.deepEqual(findings([inspect()], [], policy, today), []);
  assert.ok(inspect().notice.includes("Copyright 2024 Example Org"));
});

test("trusted notice catalog verifies contents and covers locked npm variants", () => {
  const catalog = JSON.parse(readFileSync("policy/attributions.json", "utf8"));
  const evidence = loadAttributions();
  const npm = inventoryFromLocks(evidence).filter((r) =>
    r.id.startsWith("pkg:npm/"),
  );
  const current = new Set(npm.map((row) => row.id));
  assert.deepEqual(
    Object.keys(evidence).filter(
      (id) => id.startsWith("pkg:npm/") && !current.has(id),
    ),
    [],
  );
  for (const row of npm) {
    supplement(row, evidence[row.id]);
    assert.ok(!row.coverage && row.notice && row.attribution, row.id);
  }
  const file = Object.values(catalog.documents)[0];
  assert.throws(
    () => loadAttributions({ ...catalog, documents: { bad: file } }),
    /checksum/,
  );
  assert.throws(
    () => loadAttributions({ ...catalog, documents: { bad: "../other.txt" } }),
    /path/,
  );
  assert.throws(
    () => loadAttributions({ ...catalog, documents: {} }),
    /reference/,
  );
});
test("supplemental notices preserve originals and reject mismatches", () => {
  const entry = { ...sample, integrity: "locked" };
  const row = { id, integrity: "locked", supplement: "Original NOTICE" };
  supplement(row, entry);
  assert.equal(row.notice, "Original NOTICE\n" + sample.notice);
  supplement(row, entry);
  assert.equal(row.notice, "Original NOTICE\n" + sample.notice);
  for (const change of [
    { integrity: "different" },
    { license: "ISC" },
    { runtime: "other" },
  ]) {
    const target = { id, license: "MIT", integrity: "locked" };
    supplement(target, { ...entry, ...change }, "pinned");
    assert.equal(target.coverage, "evidence mismatch");
    assert.equal(target.notice, undefined);
  }
  const incomplete = { id, coverage: "manifest mismatch", integrity: "locked" };
  supplement(incomplete, entry);
  assert.equal(incomplete.coverage, "manifest mismatch");
});
test("only the hosted Debian descriptor is separate from package checks", () => {
  const os = {
    type: "operating-system",
    "bom-ref": "os:debian@13",
    name: "debian",
    version: "13",
  };
  assert.ok(isDistribution(os));
  for (const change of [
    { type: "library" },
    { "bom-ref": "other" },
    { name: "other" },
    { version: "" },
    { purl: id },
  ])
    assert.ok(!isDistribution({ ...os, ...change }));
  const [missing] = reconcile([{ ...os, type: "library" }], [sample]);
  assert.equal(missing.coverage, "missing purl");
});

test("approved terms require an exact package, version, checksum and expression", () => {
  for (const item of [
    { id: "pkg:npm/other@1.2.3" },
    { id: "pkg:npm/sample@1.2.4" },
    { integrity: "sha512-changed" },
    { integrity: undefined },
    { license: "ISC" },
  ]) {
    assert.match(
      check(item, [], { allowed: ["MIT", "ISC"] }).join(" "),
      /package approval/,
    );
  }
  for (const overrides of [
    { approvals: undefined },
    { approvals: { [id]: { ...approval, selected: "" } } },
    { reviewedOn: "2026-02-31" },
    { reviewedOn: "2026-12-13" },
  ])
    assert.ok(check({}, [], overrides).length);
  assert.ok(check({}, [], { allowed: ["ISC"] }).length);
});
test("nested notices stay with their package and cannot replace root evidence", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "notice-tree-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const pkg = {
    name: "sample",
    version: "1.2.3",
    license: "MIT",
    checksum: sample.integrity,
  };
  for (const folder of ["vendor", "node_modules"]) mkdirSync(join(dir, folder));
  writeFileSync(join(dir, "vendor/LICENSE-MIT"), "Copyright 2024 Nested");
  writeFileSync(join(dir, "node_modules/LICENSE"), "Another package");
  writeFileSync(join(dir, "vendor/copyright.mjs"), "JS source");
  const inspect = () => component(id, dir, pkg, () => pkg);
  assert.equal(inspect().notice, undefined);
  writeFileSync(join(dir, "LICENSE"), "Terms only");
  assert.equal(inspect().attribution, undefined);
  assert.match(inspect().notice, /vendor\/LICENSE-MIT/);
  assert.match(inspect().notice, /Copyright 2024 Nested/);
  assert.doesNotMatch(inspect().notice, /Another package|JS source/);
});

test("license selection preserves AND clauses and WITH exceptions", () => {
  const attempt = (license, selected) =>
    check({ license }, [], {
      allowed: [license],
      approvals: { [id]: { ...approval, license, selected } },
    });
  for (const [license, selected] of [
    ["MIT AND BSD-3-Clause", "MIT"],
    ["Apache-2.0 WITH LLVM-exception", "Apache-2.0"],
    ["(MIT OR Apache-2.0) AND Unicode-3.0", "MIT"],
    ["MIT OR Apache-2.0", "ISC"],
  ])
    assert.ok(attempt(license, selected).length);
  assert.deepEqual(
    attempt("(MIT OR Apache-2.0) AND Unicode-3.0", "MIT AND Unicode-3.0"),
    [],
  );
});
test("GPUI artwork retains its reviewed source independently of npm installs", (t) => {
  const source = artworkSource();
  const policy = JSON.parse(readFileSync("policy/dependencies.json"));
  const lock = JSON.parse(readFileSync("policy/lucide-source.json"));
  assert.deepEqual(
    lock.assets,
    policy.vendored.filter((asset) => asset.id === source.id),
  );
  assert.equal(
    lock.archive,
    "https://registry.npmjs.org/lucide-react/-/lucide-react-1.91.0.tgz",
  );
  assert.equal(source.id, "pkg:npm/lucide-react@1.91.0");
  assert.equal(source.integrity, policy.approvals[source.id].integrity);
  assert.match(source.notice, /Lucide Icons and Contributors/);
  assert.match(source.notice, /Feather/);
  const dir = mkdtempSync(join(tmpdir(), "gpui-artwork-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  for (const { path } of lock.assets) {
    mkdirSync(join(dir, path, ".."), { recursive: true });
    writeFileSync(join(dir, path), readFileSync(path));
  }
  assert.deepEqual(artworkSource(dir), source);
  for (const { path } of lock.assets) {
    writeFileSync(join(dir, path), "changed");
    assert.throws(() => artworkSource(dir), /Unverified GPUI artwork/);
    writeFileSync(join(dir, path), readFileSync(path));
  }
});

test("only the pinned GPUI subset can use the verified Cargo font source", (t) => {
  const lock = JSON.parse(readFileSync("policy/gpui-font.json"));
  const { vendored } = JSON.parse(readFileSync("policy/dependencies.json"));
  const assets = vendored.filter((asset) => asset.id === lock.id);
  assert.deepEqual(assets, [lock.asset]);
  const cargo = parse(readFileSync("experiments/gpui-pods/Cargo.lock", "utf8"));
  assert.ok(
    cargo.package.some(
      (pkg) =>
        "pkg:cargo/" + pkg.name + "@" + pkg.version === lock.id &&
        pkg.checksum === lock.integrity,
    ),
  );
  const dir = mkdtempSync(join(tmpdir(), "gpui-font-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, lock.asset.path);
  mkdirSync(join(file, ".."), { recursive: true });
  writeFileSync(file, readFileSync(lock.asset.path));
  const source = {
    id: lock.id,
    integrity: lock.integrity,
    verifiedFonts: true,
  };
  const scan = (patch, row = source) =>
    vendoredInventory([{ ...lock.asset, ...patch }], [row], dir)[0];
  assert.equal(scan({}).vendored.license, "OFL-1.1");
  for (const bad of [
    scan({}, { ...source, integrity: "wrong" }),
    scan({}, { ...source, verifiedFonts: false }),
    scan({}, { ...source, coverage: "missing" }),
    scan({ changes: "unmodified" }),
    scan({ id: "pkg:cargo/other@1" }, { ...source, id: "pkg:cargo/other@1" }),
  ])
    assert.ok(bad.coverage);
  writeFileSync(file, "changed");
  assert.ok(scan({}).coverage);
  assert.ok(
    scan({ digest: createHash("sha256").update("changed").digest("hex") })
      .coverage,
  );
});

test("the browser toolchain installs no frontend runtime or retired layout packages", () => {
  const graph = JSON.parse(readFileSync("package-lock.json")).packages;
  const retired = JSON.parse(
    readFileSync("policy/flux-graph-intake/proposal.json"),
  );
  for (const [path, entry] of Object.entries(graph)) {
    if (!path) continue;
    assert.equal(entry.dev, true, path);
    const name = path.split("node_modules/").at(-1);
    assert.doesNotMatch(name, /react|^@xterm\/|^elkjs$/i);
    assert.ok(!retired.packages.some((pkg) => pkg.name === name), path);
  }
});

test("recorded package approvals match the lockfiles and allowed terms", () => {
  const current = JSON.parse(readFileSync("policy/dependencies.json", "utf8"));
  const locked = new Map(inventoryFromLocks().map((r) => [r.id, r]));
  assert.ok(Object.keys(current.approvals).length);
  const grants = JSON.parse(
    readFileSync("policy/repository-grants.json", "utf8"),
  );
  const pins = JSON.parse(readFileSync("policy/runtime.json", "utf8"));
  const catalog = loadAttributions();
  for (const [architecture, platform] of Object.entries(pins.platforms)) {
    const deb = Object.keys({ ...pins.packages, ...platform.debian }).map(
      (id) => {
        const r = { id };
        supplement(r, catalog[id], catalog[id].runtime);
        return r;
      },
    );
    bindRuntime(deb, current.approvals, {
      architecture,
      index: pins.index,
      manifest: platform.manifest,
      filteredRoot: platform.filteredRoot,
    });
    for (const row of deb) locked.set(row.id, row);
  }
  for (const [id, entry] of Object.entries(current.approvals)) {
    const row = locked.get(id);
    assert.ok(row, id);
    assert.equal(row.integrity, entry.integrity ?? entry.debSHA256, id);
    if (row.license) assert.equal(row.license, entry.license, id);
    const record = {
      ...sample,
      id,
      integrity: row.integrity,
      npmDev: row.npmDev,
      license: entry.license,
    };
    const checkRecord = () =>
      findings([record], [], current, current.reviewedOn);
    // Exercise selection with and without proof. The dependency job validates
    // the real Cargo cache and saved image, absent on the docs runner.
    if (["identifier-only", "lockfile-only"].includes(entry.scope)) {
      assert.ok(checkRecord().length, id);
      if (!row.licenseFiles) continue;
      supplement(row, catalog[id]);
      Object.assign(record, row, { restrictionVerified: true });
      assert.deepEqual(checkRecord(), [], id);
      for (const field of ["notice", "attribution", "integrity"]) {
        assert.ok(
          findings(
            [{ ...record, [field]: "changed" }],
            [],
            current,
            current.reviewedOn,
          ).length,
          id,
        );
      }
      continue;
    }
    if (entry.treatment === "retain-all") {
      assert.ok(checkRecord().length, id);
      const evidence = loadAttributions()[id];
      assert.deepEqual(
        entry.supplementalSHA256,
        evidence.documents.map((doc) => doc.sha256),
      );
      assert.equal(
        entry.attributionSHA256,
        createHash("sha256").update(evidence.attribution).digest("hex"),
      );
      for (const hash of Object.values(entry.noticeSHA256))
        assert.match(hash, /^[0-9a-f]{64}$/);
      if (!row.licenseFiles) continue;
      record.licenseFiles = row.licenseFiles;
      record.notice = row.notice;
      supplement(record, evidence);
    }
    if (entry.treatment === "retain-both") {
      assert.ok(checkRecord().length, id);
      assert.deepEqual(entry.obligations, ["Apache-2.0", "MIT"]);
      assert.deepEqual(Object.keys(entry.noticeSHA256).sort(), [
        "LICENSE-APACHE",
        "LICENSE-MIT",
      ]);
      for (const hash of Object.values(entry.noticeSHA256))
        assert.match(hash, /^[0-9a-f]{64}$/);
      if (!row.licenseFiles) continue; // Clean docs runner has no Cargo cache.
      record.licenseFiles = row.licenseFiles;
      record.notice = row.notice;
    }
    if (grants[id]) {
      assert.equal(entry.choiceSource, "repository-root/README.md");
      assert.equal(
        createHash("sha256").update(grants[id].readme).digest("hex"),
        entry.grantSHA256,
      );
      assert.ok(
        grants[id].source.endsWith(
          "/" + entry.repositoryRevision + "/README.md",
        ),
      );
      assert.match(entry.originalManifestSHA256, /^[a-f0-9]{64}$/);
      assert.ok(checkRecord().length, id);
      record.repositoryVerified = true;
    }
    if (row.runtimeVerified) {
      assert.ok(checkRecord().length, id);
      Object.assign(record, row);
    }
    assert.deepEqual(checkRecord(), [], id);
  }
});
test("secondary copyright credits supplement the root holder", () => {
  const row = { ...sample };
  supplement(row, { ...sample, attribution: "Other author" });
  assert.equal(row.attribution, "Example\nOther author");
});

test("legacy Cargo alternatives require a package-specific source for the MIT choice", () => {
  const cargoId = "pkg:cargo/legacy@1.2.3";
  const attempt = (license, selected, choiceSource, packageId = cargoId) =>
    check({ id: packageId, license }, [], {
      allowed: [license],
      approvals: {
        [packageId]: { ...approval, license, selected, choiceSource },
      },
    });
  for (const license of ["MIT/Apache-2.0", "Apache-2.0/MIT", "Unlicense/MIT"]) {
    assert.ok(attempt(license, "MIT").length);
    assert.ok(attempt(license, "MIT", "Cargo.toml").length);
    assert.ok(attempt(license, license, "README.md").length);
    assert.ok(attempt(license, "MIT", "README.md", id).length);
    assert.deepEqual(attempt(license, "MIT", "README.md"), []);
  }
  assert.ok(attempt("BSD-3-Clause/MIT", "MIT", "README.md").length);
  assert.ok(attempt("GPL-2.0-only/MIT", "MIT", "README.md").length);
});

test("active license families cannot authorize an unlisted package", () => {
  const current = JSON.parse(readFileSync("policy/dependencies.json", "utf8"));
  const [id, entry] = Object.entries(current.approvals)[0];
  const row = {
    ...sample,
    id: id + "-unreviewed",
    license: entry.license,
    integrity: entry.integrity,
  };
  assert.match(
    findings([row], [], current, current.reviewedOn).join(" "),
    /package approval/,
  );
});

test("development-only approval rejects runtime use, unknown scope and mixed installs", () => {
  const scoped = (scope) => ({
    ...policy,
    approvals: { [id]: { ...approval, scope } },
  });
  const dev = { ...sample, npmDev: true };
  assert.deepEqual(findings([dev], [], scoped("npm-dev"), today), []);
  for (const rows of [
    [sample],
    [dev, { ...sample, npmDev: false }],
    [{ ...dev, id: "pkg:cargo/test@1" }],
  ])
    assert.match(
      findings(rows, [], scoped("npm-dev"), today).join(" "),
      /package approval/,
    );
  assert.ok(findings([dev], [], scoped("anything"), today).length);
});

test("every npm-dev approval fails on promotion or detection in a shipped artifact", () => {
  const policy = JSON.parse(readFileSync("policy/dependencies.json", "utf8"));
  const locked = inventoryFromLocks(loadAttributions());
  const scoped = Object.entries(policy.approvals).filter(
    ([, v]) => v.scope === "npm-dev",
  );
  assert.ok(scoped.length);
  for (const [id] of scoped) {
    const row = locked.find((r) => r.id === id);
    assert.equal(row.npmDev, true, id);
    const [shipped] = reconcile([{ purl: id, type: "library" }], [row]);
    for (const copy of [shipped, { ...row, npmDev: false }])
      assert.match(
        findings([copy], [], policy, policy.reviewedOn).join(" "),
        /package approval/,
        id,
      );
  }
});

test("MPL source kits require the exact locked Cargo archives", async (t) => {
  const { stageMplSources } = await import("./supply.mjs");
  const dir = mkdtempSync(join(tmpdir(), "mpl-test-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const row = {
    id: "pkg:cargo/example@1.2.3",
    license: "MPL-2.0",
    integrity:
      "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
  };
  const archive = "example-1.2.3.crate";
  assert.throws(() => stageMplSources([row], dir, dir), /ENOENT/);
  writeFileSync(join(dir, archive), "wrong");
  assert.throws(() => stageMplSources([row], dir, dir), /checksum/);
  assert.throws(
    () =>
      stageMplSources(
        [{ ...row, id: "pkg:cargo/example@..%2Fsecret" }],
        dir,
        dir,
      ),
    /identity/,
  );
  writeFileSync(join(dir, archive), "abc");
  assert.match(stageMplSources([row], dir, dir), /MPL-SOURCES/);
  const read = (name) => readFileSync(join(dir, "MPL-SOURCES", name), "utf8");
  assert.equal(read(archive), "abc");
  assert.equal(read("SHA256SUMS"), row.integrity + "  " + archive + "\n");
  assert.match(read("LICENSE.txt"), /Mozilla Public License/);
  assert.match(read("README.txt"), /tar -xzf/);
});

test("minimal-lexical preserves all four Sun math permission notices", () => {
  const { notice } = loadAttributions()["pkg:cargo/minimal-lexical@0.2.1"];
  assert.equal(
    notice.match(/Permission to use, copy, modify, and distribute/g)?.length,
    4,
  );
  for (const name of [
    "SunPro",
    "SunSoft",
    "2004 by Sun Microsystems",
    "Ian Lance Taylor",
  ])
    assert.ok(notice.includes(name), name);
});

test("retaining both grants requires both original files and both delivered texts", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "both-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const lock = {
    name: "fixture",
    version: "1.0.0",
    license: "MIT/Apache-2.0",
    checksum: "test",
  };
  const id = "pkg:cargo/fixture@1.0.0";
  const files = {
    "LICENSE-APACHE": "Copyright 2012 Example\nApache terms\n",
    "LICENSE-MIT": "Copyright 2015 Example\nMIT terms\n",
  };
  const entry = {
    license: lock.license,
    integrity: lock.checksum,
    treatment: "retain-both",
    obligations: ["Apache-2.0", "MIT"],
    noticeSHA256: Object.fromEntries(
      Object.entries(files).map(([name, s]) => [
        name,
        createHash("sha256").update(s).digest("hex"),
      ]),
    ),
  };
  const load = () => component(id, dir, lock, () => lock);
  const run = (row = load(), grant = entry) =>
    findings(
      [row],
      [],
      { ...policy, allowed: [lock.license], approvals: { [id]: grant } },
      today,
    );
  for (const [file, body] of Object.entries(files))
    writeFileSync(join(dir, file), body);
  assert.deepEqual(run(), []);
  for (const [file, body] of Object.entries(files)) {
    assert.ok(
      run({ ...load(), notice: load().notice.replace(body, "") }).length,
    );
    writeFileSync(join(dir, file), body + "changed");
    assert.ok(run().length);
    rmSync(join(dir, file));
    assert.ok(
      run({ ...load(), notice: Object.values(files).join("\n") }).length,
    );
    writeFileSync(join(dir, file), body);
  }
  for (const change of [
    { selected: "MIT", choiceSource: "README.md" },
    { obligations: ["MIT"] },
    { obligations: ["Apache-2.0"] },
    { noticeSHA256: {} },
    { treatment: "unknown" },
  ])
    assert.ok(run(load(), { ...entry, ...change }).length);
});

test("ports retain their reference implementation credits independently", () => {
  const catalog = loadAttributions();
  const lexical = catalog["pkg:cargo/minimal-lexical@0.2.1"];
  assert.match(lexical.attribution, /Copyright 2021 Ivan Smirnov/);
  assert.match(lexical.attribution, /Copyright 2020 The fast_float authors/);
  const brotli = catalog["pkg:cargo/brotli-decompressor@6.4.2"];
  assert.match(brotli.attribution, /Copyright 2013 Google Inc/);
  assert.match(brotli.notice, /2013-2016 by the Brotli Authors/);
  assert.match(brotli.notice, /Permission is hereby granted/);
});

test("package-specific retention requires every original, supplemental text and credit", () => {
  const hash = (s) => createHash("sha256").update(s).digest("hex");
  for (const [id, license, obligations, names, count] of [
    [
      "pkg:cargo/brotli-decompressor@6.4.2",
      "BSD-3-Clause/MIT",
      ["BSD-3-Clause", "MIT"],
      ["LICENSE"],
      2,
    ],
    [
      "pkg:cargo/minimal-lexical@0.2.1",
      "MIT/Apache-2.0",
      ["Apache-2.0", "MIT", "Go BSD notice", "Sun permission notices"],
      ["LICENSE-APACHE", "LICENSE-MIT", "LICENSE.md"],
      1,
    ],
  ]) {
    const licenseFiles = Object.fromEntries(
      names.map((name) => [name, "body of " + name + "!"]),
    );
    const supplements = Array.from(
      { length: count },
      (_, i) => "supplement " + i,
    );
    const row = {
      ...sample,
      id,
      license,
      licenseFiles,
      notice: Object.values(licenseFiles).join("\n"),
    };
    supplement(row, {
      attribution: "upstream credit",
      integrity: row.integrity,
      license,
      notice: supplements.join("\n"),
      supplements,
    });
    const grant = {
      license,
      integrity: row.integrity,
      treatment: "retain-all",
      obligations,
      noticeSHA256: Object.fromEntries(
        names.map((n) => [n, hash(licenseFiles[n])]),
      ),
      supplementalSHA256: supplements.map(hash),
      attributionSHA256: hash("upstream credit"),
    };
    const run = (r = row, a = grant) =>
      findings(
        [r],
        [],
        { ...policy, allowed: [license], approvals: { [r.id]: a } },
        today,
      );
    assert.deepEqual(run(), []);
    for (const body of [...Object.values(licenseFiles), ...supplements])
      assert.ok(run({ ...row, notice: row.notice.replace(body, "") }).length);
    for (const name of names)
      assert.ok(
        run({ ...row, licenseFiles: { ...licenseFiles, [name]: "changed" } })
          .length,
      );
    assert.ok(run({ ...row, attribution: "changed" }).length);
    assert.ok(run({ ...row, id: "pkg:cargo/other@1" }).length);
    for (const change of [
      { obligations: obligations.slice(1) },
      { selected: "MIT" },
      { supplementalSHA256: [] },
      { attributionSHA256: hash("different") },
      { noticeSHA256: {} },
      { treatment: "retain-both" },
    ])
      assert.ok(run(row, { ...grant, ...change }).length);
  }
});

test("only Windows PE records for our exact app are first-party metadata", () => {
  const version = JSON.parse(readFileSync("package.json")).version;
  const audited = (purl) => ({
    purl,
    properties: [
      {
        name: "syft:package:foundBy",
        value: "cargo-auditable-binary-cataloger",
      },
      { name: "syft:location:0:path", value: "/portable/kubecmdr.exe" },
    ],
  });
  const dep = { id: "pkg:cargo/test@1.2.3" };
  const rust = [audited("pkg:cargo/gpui-pods@0.1.0"), audited(dep.id)];
  const scan = (components) =>
    reconcile([...rust, ...components], [dep], "desktop", "win32");
  const pe = (path) => ({
    name: "kubecmdr",
    version,
    type: "application",
    properties: [
      { name: "syft:package:foundBy", value: "pe-binary-package-cataloger" },
      { name: "syft:package:metadataType", value: "pe-binary" },
      { name: "syft:location:0:path", value: path },
    ],
  });
  const exe = pe("\\portable\\kubecmdr.exe");
  const setup = pe("/installer/kubecmdr-setup.exe");
  assert.deepEqual(scan([exe, setup]), [dep]);
  assert.throws(
    () => reconcile([exe, setup], [dep], "desktop", "win32"),
    /Rust/,
  );
  for (const bad of [
    { version: "0.0.0" },
    { name: "other" },
    { purl: "pkg:cargo/extra@1" },
    { type: "library" },
    { properties: [] },
    pe("/other.exe"),
    { properties: [...exe.properties, ...setup.properties] },
  ])
    assert.equal(scan([{ ...exe, ...bad }]).length, 2);
});
