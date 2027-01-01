// Offline rehearsal only. No network, signer, candidate execution or publish operation.
// read() models independently authenticated public decisions and verifier receipts.
// The private coordinator supplies candidate and opaque bytes, never decisions.
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { isDeepStrictEqual } from "node:util";

const notices = "THIRD-PARTY-NOTICES.txt";
const positive = (n) => Number.isSafeInteger(n) && n > 0;
const revision = (value) =>
  typeof value === "string" && /^[a-f0-9]{40}$/.test(value);
const hash = (body) => createHash("sha256").update(body).digest("hex");

function check(ok) {
  if (!ok) throw Error("Release evidence rejected");
}

function same(value, expected) {
  check(isDeepStrictEqual(value, expected));
}

function binaries({ os, tag }) {
  const version = tag.slice(1);
  return os === "windows"
    ? ["kubecmdr.exe", `kubecmdr_${version}_x64-setup.exe`]
    : [`kubecmdr_${version}_aarch64.dmg`];
}

export function verifyManifest(manifest, expected, files) {
  same(manifest, expected);
  const {
    repo,
    privateRepo,
    tag,
    sha,
    controller,
    workflow,
    os,
    run,
    attempt,
    artifact,
    stage,
  } = manifest;
  check(
    repo === 1493706001 &&
      privateRepo === 1499430579 &&
      attempt === 1 &&
      typeof tag === "string" &&
      /^v(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}$/.test(tag) &&
      revision(sha) &&
      revision(controller) &&
      [workflow, run, artifact].every(positive) &&
      ["windows", "macos"].includes(os) &&
      ["candidate", "signed"].includes(stage),
  );
  const apps = binaries(manifest);
  const names = [...apps, notices];
  if (stage === "signed") {
    for (const name of apps) {
      names.push(name + ".sha256");
      same(
        files[name + ".sha256"],
        Buffer.from(hash(files[name]) + "  " + name + "\n"),
      );
    }
  }
  same(Object.keys(files).sort(), [...names].sort());
  const entries = names.map((name) => {
    check(Buffer.isBuffer(files[name]) && files[name].length > 0);
    return { name, sha256: hash(files[name]) };
  });
  same(manifest, {
    repo,
    privateRepo,
    tag,
    sha,
    controller,
    workflow,
    os,
    run,
    attempt,
    artifact,
    stage,
    files: entries,
  });
}

// Exclusive host-local receipt survives a retry or interrupted operation. Keep
// this directory private, persistent and shared across coordinator processes.
function consume(ledger, decision) {
  try {
    writeFileSync(join(ledger, String(decision.id)), JSON.stringify(decision), {
      flag: "wx",
      mode: 0o600,
      flush: true,
    });
  } catch (error) {
    if (error.code === "EEXIST") throw Error("Approval already consumed");
    throw error;
  }
}

function checkSigning({ tag, clearance, signing }, candidate) {
  const { id, reviewer, tagObject } = signing;
  check(
    candidate.stage === "candidate" &&
      positive(id) &&
      revision(tagObject) &&
      positive(reviewer) &&
      reviewer !== 152498,
  );
  same(tag, {
    repo: 1493706001,
    name: candidate.tag,
    sha: candidate.sha,
    object: tagObject,
    immutable: true,
    verified: true,
  });
  same(clearance, { os: candidate.os, tagObject, cleared: true });
  const identity =
    candidate.os === "windows"
      ? {
          environment: "windows-signing",
          issuer: "https://token.actions.githubusercontent.com",
          subject: "repo:dadasco/kubecmdr:environment:windows-signing",
          profile: "synthetic-profile",
        }
      : { environment: "macos-release" };
  same(signing, {
    id,
    approved: true,
    reviewer,
    requestedBy: 152498,
    tagObject,
    manifest: candidate,
    ...identity,
  });
}

export function admitSigning({ ledger, read, candidate, files }) {
  const state = structuredClone(read());
  checkSigning(state, candidate);
  verifyManifest(candidate, state.signing.manifest, files);
  consume(ledger, state.signing);
}

function checkFinal({ ledger, candidate, signed, notes, files }, state) {
  const { signing, publication, receipt } = state;
  checkSigning(state, candidate);
  same(
    JSON.parse(readFileSync(join(ledger, String(signing.id)), "utf8")),
    signing,
  );
  check(
    positive(publication.id) &&
      publication.id !== signing.id &&
      typeof notes === "string" &&
      notes.trim().length > 0,
  );
  same(publication, {
    id: publication.id,
    approved: true,
    maintainer: 152498,
    tagObject: signing.tagObject,
    manifest: signed,
    notes,
  });
  same(receipt, { signingId: signing.id, manifest: signed, verified: true });
  same(signed, { ...candidate, stage: "signed", files: signed.files });
  verifyManifest(signed, publication.manifest, files);
  for (const entry of candidate.files) {
    check(
      (entry.sha256 === hash(files[entry.name])) === (entry.name === notices),
    );
  }
}

export function rehearseDraft(request) {
  const { signed, files, read, ledger, releases, notes } = request;
  const state = structuredClone(read());
  checkFinal(request, state);
  consume(ledger, state.publication);
  const metadata = {
    draft: true,
    tag: signed.tag,
    sha: signed.sha,
    tagObject: state.tag.object,
    notes,
  };
  // Only an explicit absence permits creation. Never update a prior release.
  let result = releases.download(signed.tag);
  if (result === null) {
    same(read(), state);
    const copy = Object.fromEntries(
      Object.entries(files).map(([name, data]) => [name, Buffer.from(data)]),
    );
    verifyManifest(signed, state.publication.manifest, copy);
    releases.createDraft({ ...metadata, files: copy });
    result = releases.download(signed.tag);
  }
  const { files: downloaded, ...draft } = result;
  same(draft, metadata);
  const current = read();
  same(current, state);
  checkFinal({ ...request, files: downloaded }, current);
  return signed.files;
}
