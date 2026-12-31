// Only the trusted App installation supplies the host key and private GET.
// A receipt is supplementary evidence. verifySwiftVMRun separately matches
// every field to the successful Actions job and exact public revision.
import { createHash, createPublicKey, verify } from "node:crypto";
import { id } from "./github.mjs";

export const receiptKey =
  "MCowBQYDK2VwAyEAq+JYPfDD1se3kOJqz/S1BWCVyKvpti1MTTQMwbFaj6A=";
const domain = Buffer.from("kubecmdr-swiftvm-host-receipt-v1\n");

function check(ok) {
  if (!ok) throw Error("Unverified host receipt");
}

function decode(bytes, slot, pin) {
  const key = createPublicKey({
    key: Buffer.from(pin, "base64"),
    type: "spki",
    format: "der",
  });
  const message = bytes.subarray(64);
  check(
    key.asymmetricKeyType === "ed25519" &&
      message.subarray(0, domain.length).equals(domain) &&
      verify(null, message, key, bytes.subarray(0, 64)),
  );
  const text = new TextDecoder("utf-8", {
    fatal: true,
    ignoreBOM: true,
  }).decode(message.subarray(domain.length));
  const row = JSON.parse(text);
  // Match the exact sorted, compact JSON emitted by the host. This also
  // excludes duplicate keys, extra properties and ambiguous numeric forms.
  const fields = [
    "attempt",
    "baseSha",
    "controller",
    "expires",
    "headSha",
    "jobId",
    "merge",
    "os",
    "prNumber",
    "privateId",
    "repoId",
    "runId",
    "runnerId",
    "slot",
    "sourceRepoId",
    "version",
  ];
  const sha = (s) => typeof s === "string" && /^[a-f0-9]{40}$/.test(s);
  check(
    JSON.stringify(row, fields) === text &&
      row.version === 1 &&
      row.attempt === 1 &&
      row.slot === slot &&
      row.privateId === 1499430579 &&
      row.repoId === 1493706001 &&
      row.sourceRepoId === row.repoId &&
      [row.prNumber, row.runId, row.jobId, row.runnerId, row.expires].every(
        id,
      ) &&
      /^[1-9]\d{9}$/.test(String(row.expires)) &&
      [row.baseSha, row.headSha, row.merge, row.controller].every(sha) &&
      new Set([row.baseSha, row.headSha, row.merge]).size === 3 &&
      ["macos", "windows", "linux"].includes(row.os),
  );
  return row;
}

export async function readHostReceipt(get, slot, pin) {
  try {
    check(typeof slot === "string" && /^swift-[0-9a-f]{32}$/.test(slot));
    const name = "tags/swift-receipt-v1-" + slot;
    const ref = await get("git/ref/" + name);
    const sha = ref.object.sha;
    check(
      ref.ref === "refs/" + name &&
        ref.object.type === "blob" &&
        typeof sha === "string" &&
        /^[a-f0-9]{40}$/.test(sha),
    );
    const blob = await get("git/blobs/" + sha);
    check(
      blob.sha === sha &&
        blob.encoding === "base64" &&
        id(blob.size) &&
        blob.size <= 2048 &&
        typeof blob.content === "string" &&
        blob.content.length <= 4096,
    );
    const encoded = blob.content.replaceAll("\n", "");
    const bytes = Buffer.from(encoded, "base64");
    check(
      bytes.length === blob.size &&
        bytes.toString("base64") === encoded &&
        createHash("sha1")
          .update("blob " + bytes.length + "\0")
          .update(bytes)
          .digest("hex") === sha,
    );
    const row = decode(bytes, slot, pin);
    const main = await get("git/ref/heads/main");
    check(
      main.ref === "refs/heads/main" &&
        main.object.type === "commit" &&
        main.object.sha === row.controller,
    );
    const again = await get("git/ref/" + name);
    check(
      again.ref === "refs/" + name &&
        again.object.type === "blob" &&
        again.object.sha === sha,
    );
    return row;
  } catch {
    // Never propagate private data, parser excerpts or request diagnostics.
    throw Error("Unverified host receipt");
  }
}
