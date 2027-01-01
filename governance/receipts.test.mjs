import test from "node:test";
import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { installation } from "./installation.mjs";
import { readHostReceipt } from "./receipts.mjs";

const slot = "swift-" + "0".repeat(32);
const receipt = {
  attempt: 1,
  baseSha: "a".repeat(40),
  controller: "b".repeat(40),
  expires: 1900007200,
  headSha: "c".repeat(40),
  jobId: 22,
  merge: "d".repeat(40),
  os: "linux",
  prNumber: 7,
  privateId: 1499430579,
  repoId: 1493706001,
  runId: 10,
  runnerId: 33,
  slot,
  sourceRepoId: 1493706001,
  version: 1,
};
function fixture(value = receipt) {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const pin = publicKey
    .export({ type: "spki", format: "der" })
    .toString("base64");
  const data = Buffer.from(
    "kubecmdr-swiftvm-host-receipt-v1\n" + JSON.stringify(value),
  );
  const signature = sign(null, data, privateKey);
  const bytes = Buffer.concat([signature, data]);
  const sha = createHash("sha1")
    .update("blob " + bytes.length + "\0")
    .update(bytes)
    .digest("hex");
  const blob = {
    sha,
    size: bytes.length,
    encoding: "base64",
    content:
      bytes
        .toString("base64")
        .match(/.{1,60}/g)
        .join("\n") + "\n",
  };
  const ref = {
    ref: "refs/tags/swift-receipt-v1-" + slot,
    object: { type: "blob", sha },
  };
  const main = {
    ref: "refs/heads/main",
    object: { type: "commit", sha: receipt.controller },
  };
  const get = async (path) => {
    if (path === "git/ref/tags/swift-receipt-v1-" + slot) return ref;
    if (path === "git/blobs/" + sha) return blob;
    if (path === "git/ref/heads/main") return main;
    throw Error("unexpected private read");
  };
  return { pin, ref, main, blob, get };
}

test("private receipt reads need the host signature, exact slot, blob and current main", async () => {
  const read = ({ get, pin }) => readHostReceipt(get, slot, pin);
  assert.deepEqual(await read(fixture()), receipt);
  for (const change of [
    (f) => (f.pin = fixture().pin),
    (f) => {
      const get = f.get;
      let seen = false;
      f.get = async (path) => {
        if (path.startsWith("git/ref/tags/")) {
          if (seen)
            return {
              ref: f.ref.ref,
              object: { type: "blob", sha: "f".repeat(40) },
            };
          seen = true;
        }
        return get(path);
      };
    },
    (f) => (f.ref.ref += "extra"),
    (f) => (f.ref.object.type = "commit"),
    (f) => (f.ref.object.sha = "e".repeat(40)),
    (f) => f.blob.size++,
    (f) => (f.blob.content = "!" + f.blob.content),
    (f) => (f.blob.sha = "e".repeat(40)),
    (f) => (f.main.object.sha = "f".repeat(40)),
    (f) =>
      (f.get = async () => {
        throw Error("synthetic private data " + slot);
      }),
  ]) {
    const f = fixture();
    change(f);
    await assert.rejects(read(f), { message: "Unverified host receipt" });
  }
  for (const fields of [
    { slot: "swift-" + "a".repeat(32) },
    { attempt: 2 },
    { runnerId: false },
    { extra: "synthetic" },
    { version: 2 },
    { repoId: 42 },
  ])
    await assert.rejects(read(fixture({ ...receipt, ...fields })), {
      message: "Unverified host receipt",
    });
  const f = fixture();
  let requests = 0;
  await assert.rejects(
    readHostReceipt(async () => requests++, slot + "/other", f.pin),
  );
  assert.equal(requests, 0);
});

test("receipt installation mints only private contents read access and rejects a different signing key", async () => {
  const { privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
  const config = {
    repoId: 1493706001,
    organizationId: 206176390,
    maintainerId: 152498,
    issuer: 15368,
    appId: 61,
    installationId: 62,
    releaseId: 63,
  };
  const owner = { id: config.organizationId };
  const issued = [],
    paths = [];
  const f = fixture();
  let broad = false;
  async function send(url, options) {
    let body;
    if (url.endsWith("/installation"))
      body = {
        id: 62,
        app_id: 61,
        account: owner,
        repository_selection: "selected",
        suspended_at: null,
        permissions: { contents: "read" },
      };
    else if (url.endsWith("/access_tokens")) {
      const grant = JSON.parse(options.body);
      const secondary = grant.repository_ids[0] === receipt.privateId;
      if (secondary) issued.push(structuredClone(grant));
      if (secondary && broad) grant.permissions.actions = "read";
      body = { ...grant, token: secondary ? "secondary" : "primary" };
    } else if (url.endsWith("/repositories")) {
      const secondary = options.headers.Authorization === "Bearer secondary";
      body = {
        total_count: 1,
        repositories: [
          {
            owner,
            private: secondary,
            id: secondary ? receipt.privateId : config.repoId,
            full_name: secondary ? "dadasco/test" : "dadasco/kubecmdr",
          },
        ],
      };
    } else {
      paths.push([options.method, options.headers.Authorization, url]);
      body = await f.get(
        url.slice("https://api.github.com/repos/dadasco/test/".length),
      );
    }
    return { ok: true, json: async () => body };
  }
  const api = await installation(config, privateKey, send);
  assert.equal(typeof api.readHostReceipt, "function");
  await assert.rejects(api.readHostReceipt(slot + "\n"));
  assert.equal(issued.length, 0);
  await assert.rejects(api.readHostReceipt(slot), {
    message: "Unverified host receipt",
  });
  assert.deepEqual(issued, [
    {
      repository_ids: [receipt.privateId],
      permissions: { contents: "read", metadata: "read" },
    },
  ]);
  assert.deepEqual(
    paths.slice(0, 2),
    ["git/ref/tags/swift-receipt-v1-" + slot, "git/blobs/" + f.blob.sha].map(
      (p) => [
        "GET",
        "Bearer secondary",
        "https://api.github.com/repos/dadasco/test/" + p,
      ],
    ),
  );
  broad = true;
  const previous = paths.length;
  await assert.rejects(
    (await installation(config, privateKey, send)).readHostReceipt(slot),
  );
  assert.equal(paths.length, previous);
});
