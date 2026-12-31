import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import {
  verifyManifest,
  admitSigning,
  rehearseDraft,
} from "./release-manifest.mjs";

const hash = (body) => createHash("sha256").update(body).digest("hex");
const notices = "THIRD-PARTY-NOTICES.txt";

function fixture(t, os = "windows") {
  const ledger = mkdtempSync(join(tmpdir(), "rehearsal-"));
  t.after(() => rmSync(ledger, { recursive: true, force: true }));
  const source = {
    repo: 1493706001,
    privateRepo: 1499430579,
    tag: "v1.2.3",
    sha: "a".repeat(40),
    controller: "b".repeat(40),
    workflow: 42,
    os,
    run: 91,
    attempt: 1,
    artifact: 33,
  };
  const windows = os === "windows";
  const names = windows
    ? ["kubecmdr.exe", "kubecmdr_1.2.3_x64-setup.exe"]
    : ["kubecmdr_1.2.3_aarch64.dmg"];
  const files = Object.fromEntries(
    names.map((name) => [name, Buffer.from("unsigned " + name)]),
  );
  files[notices] = Buffer.from("credits");
  const signedFiles = { ...files };
  for (const name of names) {
    signedFiles[name] = Buffer.from("simulated signed " + name);
    signedFiles[name + ".sha256"] = Buffer.from(
      hash(signedFiles[name]) + "  " + name + "\n",
    );
  }
  function manifest(stage, assets) {
    return {
      ...source,
      stage,
      files: Object.entries(assets).map(([name, body]) => ({
        name,
        sha256: hash(body),
      })),
    };
  }
  const candidate = manifest("candidate", files);
  const signed = manifest("signed", signedFiles);
  const notes = "Test release";
  const tagObject = "c".repeat(40);
  const tag = {
    repo: source.repo,
    name: source.tag,
    sha: source.sha,
    object: tagObject,
    immutable: true,
    verified: true,
  };
  const signing = {
    id: 101,
    approved: true,
    reviewer: 97,
    requestedBy: 152498,
    tagObject,
    manifest: candidate,
    environment: windows ? "windows-signing" : "macos-release",
    ...(windows
      ? {
          issuer: "https://token.actions.githubusercontent.com",
          subject: "repo:dadasco/kubecmdr:environment:windows-signing",
          profile: "synthetic-profile",
        }
      : {}),
  };
  const state = structuredClone({
    tag,
    clearance: { os, tagObject, cleared: true },
    signing,
    receipt: { signingId: 101, manifest: signed, verified: true },
    publication: {
      id: 102,
      approved: true,
      maintainer: 152498,
      tagObject,
      manifest: signed,
      notes,
    },
  });
  const read = () => structuredClone(state);
  const releases = {
    draft: null,
    download() {
      return this.draft;
    },
    createDraft(draft) {
      assert.equal(this.draft, null);
      this.draft = draft;
    },
  };
  const sign = { ledger, read, candidate, files };
  const promote = {
    ledger,
    read,
    candidate,
    signed,
    files: signedFiles,
    notes,
    releases,
  };
  return { state, sign, promote, releases, manifest };
}

test("only independently approved identities, filenames and bytes pass", (t) => {
  const {
    sign: { candidate, files },
  } = fixture(t);
  const expected = structuredClone(candidate);
  verifyManifest(candidate, expected, files);
  for (const [key, value] of Object.entries({
    repo: 1,
    privateRepo: 2,
    tag: "v1.2.4",
    sha: "f".repeat(40),
    controller: "d".repeat(40),
    workflow: 43,
    os: "macos",
    run: 90,
    attempt: 2,
    artifact: 34,
    stage: "preview",
    unknown: true,
  })) {
    assert.throws(() =>
      verifyManifest({ ...candidate, [key]: value }, expected, files),
    );
  }
  assert.throws(() =>
    verifyManifest(candidate, expected, {
      ...files,
      logs: Buffer.from("private"),
    }),
  );
  assert.throws(() =>
    verifyManifest(candidate, expected, {
      ...files,
      "kubecmdr.exe": Buffer.from("swapped"),
    }),
  );
  for (const change of [
    { stage: "preview" },
    { os: "linux" },
    { attempt: 2 },
    { artifact: 0 },
    { run: true },
    { repo: 1 },
    { tag: "v1.2.3-rc" },
    { sha: "" },
    { secret: "synthetic" },
    { files: [...candidate.files, candidate.files[0]] },
  ]) {
    const bad = { ...candidate, ...change };
    assert.throws(() => verifyManifest(bad, bad, files));
  }
  for (const name of ["../kubecmdr.exe", "..\\kubecmdr.exe", "private.log"]) {
    const bad = structuredClone(candidate);
    bad.files[0].name = name;
    const unsafe = { ...files, [name]: files["kubecmdr.exe"] };
    delete unsafe["kubecmdr.exe"];
    assert.throws(() => verifyManifest(bad, bad, unsafe));
  }
});

for (const os of ["windows", "macos"]) {
  test(
    os + " signing and final approval are distinct, one-use and draft only",
    (t) => {
      const { sign, promote, releases } = fixture(t, os);
      assert.throws(() => rehearseDraft(promote));
      assert.equal(releases.draft, null);
      admitSigning(sign);
      assert.throws(() => admitSigning({ ...sign }), /consumed/);
      const result = rehearseDraft(promote);
      assert.deepEqual(result, promote.signed.files);
      assert.equal(releases.draft.draft, true);
      assert.deepEqual(releases.draft.files, promote.files);
      assert.throws(() => rehearseDraft({ ...promote }), /consumed/);
    },
  );
}

test("refuse missing approvals, replaced tags, unprotected identities and replayed previews", (t) => {
  for (const change of [
    (s) => delete s.signing,
    (s) => (s.signing.approved = false),
    (s) => (s.signing.reviewer = 152498),
    (s) => (s.signing.environment = "windows-preview"),
    (s) => (s.signing.subject = "private"),
    (s) => (s.signing.issuer = "private"),
    (s) => (s.signing.profile = "other"),
    (s) => delete s.tag,
    (s) => (s.tag.verified = false),
    (s) => (s.tag.immutable = false),
    (s) => (s.tag.object = "e".repeat(40)),
    (s) => (s.tag.sha = "a".repeat(39) + "b"),
    (s) => (s.signing.manifest.stage = "preview"),
    (s) => (s.clearance.os = "macos"),
    (s) => (s.clearance.cleared = false),
  ]) {
    const { state, sign } = fixture(t);
    change(state);
    assert.throws(() => admitSigning(sign));
  }
  const { sign } = fixture(t);
  sign.files["kubecmdr.exe"][0] = 0;
  assert.throws(() => admitSigning(sign));
});

test("separate final authorization binds reviewed bytes, verifier, platform, tag and notes", (t) => {
  for (const change of [
    (s) => delete s.publication,
    (s) => (s.publication.approved = false),
    (s) => (s.publication.maintainer = 97),
    (s) => (s.publication.id = 101),
    (s) => (s.publication.notes = "other"),
    (s) => (s.publication.manifest.sha = "d".repeat(40)),
    (s) => (s.receipt.verified = false),
    (s) => (s.receipt.signingId = 105),
    (s) => (s.receipt.manifest.stage = "preview"),
    (s) => (s.tag.object = "d".repeat(40)),
    (s) => (s.clearance.cleared = false),
    (s) => (s.signing.approved = false),
  ]) {
    const { state, sign, promote, releases } = fixture(t);
    admitSigning(sign);
    change(state);
    assert.throws(() => rehearseDraft(promote));
    assert.equal(releases.draft, null);
  }
});

test("even paired approvals cannot substitute another run, preview bytes, checksums or notices", (t) => {
  for (const problem of ["run", "preview", "checksum", "notices", "missing"]) {
    const { state, sign, promote, manifest, releases } = fixture(t);
    admitSigning(sign);
    const files = promote.files;
    const name = "kubecmdr.exe";
    if (problem === "preview") {
      files[name] = sign.files[name];
      files[name + ".sha256"] = Buffer.from(
        hash(files[name]) + "  " + name + "\n",
      );
    }
    if (problem === "checksum") files[name + ".sha256"] = Buffer.from("wrong");
    if (problem === "notices") files[notices] = Buffer.from("other");
    if (problem === "missing") delete files[notices];
    const changed = manifest("signed", files);
    if (problem === "run") changed.run = 123;
    promote.signed =
      state.receipt.manifest =
      state.publication.manifest =
        changed;
    assert.throws(() => rehearseDraft(promote));
    assert.equal(releases.draft, null);
  }
});

test("never change published or mismatched drafts, consume approval before a failed attempt", (t) => {
  for (const mutation of [
    (d) => (d.draft = false),
    (d) => (d.notes = "other"),
    (d) => (d.files["kubecmdr.exe"] = Buffer.from("different")),
  ]) {
    const { sign, promote, releases, state } = fixture(t);
    admitSigning(sign);
    rehearseDraft(promote);
    state.publication.id++;
    mutation(releases.draft);
    const prior = JSON.stringify(releases.draft);
    assert.throws(() => rehearseDraft(promote));
    assert.equal(JSON.stringify(releases.draft), prior);
    releases.draft = null;
    assert.throws(() => rehearseDraft(promote), /consumed/);
  }
});

test("re-download and recheck authorization after staging", (t) => {
  for (const mutate of [
    (d, s) => (s.tag.object = "e".repeat(40)),
    (d, s) => (s.publication.approved = false),
    (d) => (d.files["kubecmdr.exe"][0] = 0),
    (d) => (d.files["other"] = Buffer.from("unexpected")),
  ]) {
    const { sign, promote, releases, state } = fixture(t);
    admitSigning(sign);
    releases.download = function () {
      if (this.draft) mutate(this.draft, state);
      return this.draft;
    };
    assert.throws(() => rehearseDraft(promote));
    assert.equal(releases.draft.draft, true);
  }
});

test("do not ignore a conflicting draft even if the next read would match", (t) => {
  const { sign, promote, releases, state } = fixture(t);
  admitSigning(sign);
  rehearseDraft(promote);
  state.publication.id++;
  let first = true;
  releases.download = function () {
    if (!first) return this.draft;
    first = false;
    return { ...this.draft, notes: "conflicting" };
  };
  assert.throws(() => rehearseDraft(promote));
});

test("re-check approved bytes before draft creation", (t) => {
  const { sign, promote, releases } = fixture(t);
  admitSigning(sign);
  releases.download = function () {
    if (!this.draft) promote.files["kubecmdr.exe"][0] = 0;
    return this.draft;
  };
  assert.throws(() => rehearseDraft(promote));
  assert.equal(releases.draft, null);
});
