import test from "node:test";
import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { readFile, writeFile } from "node:fs/promises";
import { approved } from "./cla-activation.mjs";
import { linkedAuthor } from "./cla-integration.mjs";
import {
  provisionInput,
  provisionMessage,
  requireProvisionRun,
} from "./cla-provision.mjs";
import { withStorage } from "./cla-storage.mjs";

const baseSha = "a".repeat(40);
const source = {
  repoId: 1493706001,
  sourceRepoId: 20,
  prNumber: 8,
  headSha: "b".repeat(40),
  baseSha,
};
const target = {
  ...source,
  sourceRepoId: source.repoId,
  prNumber: 9,
  headSha: "c".repeat(40),
};
const issued = 1800000000000;
const env = {
  GITHUB_RUN_ID: "123",
  GITHUB_SHA: baseSha,
  GITHUB_WORKFLOW_SHA: baseSha,
  GITHUB_JOB: "provision",
  GITHUB_WORKFLOW_REF:
    "dadasco/kubecmdr/.github/workflows/cla-provision.yml@refs/heads/main",
  GITHUB_REF: "refs/heads/main",
  GITHUB_EVENT_NAME: "workflow_dispatch",
  GITHUB_ACTOR_ID: "152498",
  GITHUB_REPOSITORY_ID: "1493706001",
  GITHUB_RUN_ATTEMPT: "1",
  CLA_PROVISION_ENABLED: "true",
  CLA_INTEGRATION_REVIEW: "true",
  CLA_COLLECTION_ENABLED: "true",
  R2_ACCOUNT_ID: "c".repeat(32),
  R2_ACCESS_KEY_ID: "d".repeat(32),
  R2_SECRET_ACCESS_KEY: "example",
};
function example(change = () => {}) {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const text = publicKey
    .export({ format: "der", type: "spki" })
    .toString("base64");
  const signer = 12,
    repositoryId = 10,
    tip = "a".repeat(40);
  const anchor = createHash("sha256")
    .update(
      JSON.stringify([
        "kubecmdr/cla-custodian/v1",
        repositoryId,
        tip,
        signer,
        text,
      ]),
    )
    .digest("hex");
  const person = { id: linkedAuthor, organizationId: null };
  const validUntil = issued + 1000000;
  const row = {
    ...source,
    ...person,
    revision: approved.revision,
    authorized: true,
    disputed: false,
    revoked: false,
    acceptedAt: issued - 50,
    expiresAt: validUntil,
    commentId: 142,
    acceptancePR: 8,
    pendingAtAcceptance: true,
  };
  const snapshot = {
    ...source,
    open: true,
    complete: true,
    createdAt: issued - 100,
    validUntil,
    people: [person],
    decisions: [row],
  };
  const decision = {
    domain: "kubecmdr/cla-decisions/v1",
    revision: approved.revision,
    privacy: approved.privacy,
    snapshot,
  };
  const data = {
    run: "123",
    issued,
    source: { ...source },
    target: { ...target },
    decision,
    repositoryId,
    tip,
    signer,
    text,
  };
  change(data, row);
  data.signature = sign(null, provisionMessage(data), privateKey).toString(
    "base64url",
  );
  return {
    data,
    anchor,
    read: (extra = {}, time = issued, pin = anchor) =>
      provisionInput(
        {
          ...env,
          CLA_PROVISION: Buffer.from(JSON.stringify(data)).toString(
            "base64url",
          ),
          ...extra,
        },
        time,
        pin,
      ),
  };
}
test("private decision requires signed scope, current run, personal ownership and a short lifetime", async () => {
  const x = example();
  assert.deepEqual((await x.read()).snapshot, x.data.decision.snapshot);
  await assert.rejects(x.read({ GITHUB_RUN_ID: "124" }));
  await assert.rejects(x.read({}, issued + 900000));
  await assert.rejects(x.read({}, issued - 1));
  await assert.rejects(x.read({}, issued, "0".repeat(64)));
  x.data.target.headSha = "d".repeat(40);
  await assert.rejects(x.read());
  for (const mutate of [
    (_, r) => (r.disputed = true),
    (_, r) => (r.authorized = false),
    (_, r) => (r.revoked = true),
    (_, r) => r.acceptancePR++,
    (_, r) => (r.organizationId = 17),
    (_, r) => (r.acceptedAt = issued + 1),
    (d) => (d.source.headSha = "e".repeat(40)),
    (d) => (d.target.prNumber = source.prNumber),
    (d) => (d.decision.privacy = "0".repeat(64)),
    (d) => (d.decision.snapshot.validUntil = issued + 86400001),
  ])
    await assert.rejects(example(mutate).read());
});
test("provisioning requires trusted main, both approvals, explicit enablement and no live merge", async () => {
  const actor = { id: 152498 },
    repo = { id: 1493706001 };
  const r = {
    id: 123,
    path: ".github/workflows/cla-provision.yml",
    status: "in_progress",
    event: "workflow_dispatch",
    head_branch: "main",
    head_sha: baseSha,
    run_attempt: 1,
    actor,
    triggering_actor: actor,
    repository: repo,
    head_repository: repo,
  };
  const approvals = [
    {
      user: actor,
      state: "approved",
      environments: [
        { name: "cla-reader", id: 31202630341 },
        { name: "cla-intake", id: 31202628643 },
      ],
    },
  ];
  const call = async (p) =>
    p.endsWith("/main")
      ? { protected: true, commit: { sha: baseSha } }
      : p.endsWith("/approvals")
        ? approvals
        : r;
  await requireProvisionRun(env, call);
  for (const change of [
    { GITHUB_RUN_ATTEMPT: "2" },
    { GITHUB_ACTOR_ID: "1" },
    { GITHUB_SHA: "2".repeat(40) },
    { CLA_PROVISION_ENABLED: "" },
    { CLA_EXTERNAL_ENABLED: "true" },
    { CLA_INTEGRATION_REVIEW: "" },
  ])
    await assert.rejects(requireProvisionRun({ ...env, ...change }, call));
  approvals[0].environments.pop();
  await assert.rejects(requireProvisionRun(env, call));
});
test("decision storage creates once under suspension and rejects withdrawal, conflicts and ambiguous writes", async () => {
  const { digest, bytes } = await example().read();
  for (const fault of [
    "none",
    "withdrawn",
    "during",
    "denied",
    "open",
    "conflict",
    "lost",
    "altered",
  ]) {
    let writes = 0;
    const run = async (cmd, args, options) => {
      assert.equal(cmd, "aws");
      assert.equal(options.env.AWS_MAX_ATTEMPTS, "1");
      assert.equal(args[args.indexOf("--bucket") + 1], "kubecmdr-cla");
      const key = args[args.indexOf("--key") + 1];
      if (args[1] === "put-object") {
        writes++;
        assert.equal(key, "v1/decisions/" + digest);
        assert.equal(args[args.indexOf("--if-none-match") + 1], "*");
        assert.deepEqual(await readFile(args.at(-1)), bytes);
        if (fault === "lost" || fault === "conflict")
          throw Error("write failed");
        return {};
      }
      assert.equal(args[1], "get-object");
      if (key === "v1/order/current") {
        await writeFile(
          args.at(-1),
          JSON.stringify({
            binding: "0".repeat(64),
            status: fault === "open" ? "open" : "suspended",
            decision: null,
          }),
        );
        return { stdout: JSON.stringify({ ETag: '"' + "1".repeat(32) + '"' }) };
      }
      if (key === "v1/withdrawn/" + digest) {
        if (fault === "withdrawn" || (fault === "during" && writes)) return {};
        throw {
          code: 254,
          stderr: JSON.stringify(
            {
              Code: fault === "denied" ? "AccessDenied" : "NoSuchKey",
              Message: "missing",
            },
            null,
            4,
          ),
        };
      }
      assert.equal(key, "v1/decisions/" + digest);
      await writeFile(args.at(-1), fault === "altered" ? "{}" : bytes);
    };
    const work = withStorage(
      "provision",
      env,
      async (store, read, order, insert) => {
        assert.deepEqual(Object.keys(store), ["lookup"]);
        assert.equal(order, undefined);
        await insert(digest, bytes);
        await assert.rejects(insert(digest, bytes));
      },
      run,
    );
    if (fault === "none") await work;
    else await assert.rejects(work);
    assert.equal(
      writes,
      ["open", "denied", "withdrawn"].includes(fault) ? 0 : 1,
      fault,
    );
  }
});

test("preflight and readback cannot write, the writer rechecks and stops on drift", async () => {
  const { provisionStage } = await import("./cla-provision.mjs");
  const packet = await example().read();
  const calls = [];
  const io = {
    checkCurrent: async () => calls.push("check"),
    insert: async (k, b) => {
      assert.equal(k, packet.digest);
      assert.deepEqual(b, packet.bytes);
      calls.push("write");
    },
    read: async (k) => {
      assert.equal(k, packet.digest);
      calls.push("read");
      return packet.bytes;
    },
    now: () => issued,
  };
  for (const [role, steps] of [
    ["before", []],
    ["provision", ["write", "read"]],
    ["after", ["read"]],
  ]) {
    calls.length = 0;
    await provisionStage(role, packet, io);
    assert.deepEqual(calls, ["check", ...steps, "check"]);
  }
  for (const now of [issued - 1, issued + 900000]) {
    calls.length = 0;
    await assert.rejects(
      provisionStage("provision", packet, { ...io, now: () => now }),
    );
    assert.deepEqual(calls, ["check"]);
  }
  await assert.rejects(
    provisionStage("after", packet, {
      ...io,
      read: async () => Buffer.from("{}"),
    }),
  );
  calls.length = 0;
  await assert.rejects(
    provisionStage("provision", packet, {
      ...io,
      checkCurrent: async () => {
        if (calls.length) throw Error("drift");
      },
    }),
  );
  assert.deepEqual(calls, ["write", "read"]);
});
test("local provisioning rejects unpinned keys and clears the passphrase", async () => {
  const { prepareProvision } = await import("./cla-local-signer.mjs");
  const passphrase = Buffer.from("synthetic");
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const pem = privateKey.export({
    format: "pem",
    type: "pkcs8",
    cipher: "aes-256-cbc",
    passphrase,
  });
  const { data } = example();
  data.text = publicKey
    .export({ format: "der", type: "spki" })
    .toString("base64");
  await assert.rejects(prepareProvision(Buffer.from(pem), passphrase, data));
  assert.ok(passphrase.every((v) => v === 0));
});
