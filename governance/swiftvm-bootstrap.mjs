import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

const digest = (value) => createHash("sha256").update(value).digest("hex");
const sha = (value) =>
  typeof value === "string" && /^[a-f0-9]{40}$/.test(value);
const owner = (account) => account?.id === 152498 && account.type === "User";
const signed = (row) =>
  row.commit.verification.verified === true &&
  row.commit.verification.reason === "valid";
function check(ok) {
  if (!ok) throw Error("Unverified controller revision");
}

// Derive the only permitted replacement from the verified main checkout.
// Never import, execute or extract a pin from the candidate's policy file.
function cleanupBlob(pin) {
  const before = readFileSync(
    new URL("./swiftvm-policy.mjs", import.meta.url),
    "utf8",
  ).replaceAll("\r\n", "\n");
  const declaration = /^export const swiftPolicy = [\s\S]*?;$/gm;
  check(before.match(declaration)?.length === 1);
  const bytes = Buffer.from(
    before.replace(
      declaration,
      'export const swiftPolicy = Object.freeze({\n  controller:\n    "' +
        pin +
        '",\n});',
    ),
  );
  return createHash("sha1")
    .update("blob " + bytes.length + "\0")
    .update(bytes)
    .digest("hex");
}

// A GitHub merge SHA is unknown until after the protected merge. Resolve
// the reviewed ordered parents and exact tree to one concrete private tip.
// Every subsequent run, job, receipt and ref check uses that concrete pin.
export async function resolveController(get, expected) {
  if (typeof expected === "string") {
    check(/^[a-f0-9]{64}$/.test(expected));
    return expected;
  }
  check(
    typeof expected?.bootstrap === "string" &&
      /^[a-f0-9]{64}$/.test(expected.bootstrap),
  );
  const main = await get("git/ref/heads/main");
  check(
    main.ref === "refs/heads/main" &&
      main.object.type === "commit" &&
      sha(main.object.sha),
  );
  const tip = main.object.sha;
  const merge = await get("commits/" + tip);
  check(
    merge.sha === tip &&
      signed(merge) &&
      owner(merge.author) &&
      merge.committer.id === 19864447 &&
      merge.committer.login === "web-flow" &&
      merge.committer.type === "User" &&
      Array.isArray(merge.parents) &&
      merge.parents.length === 2,
  );
  const [base, head] = merge.parents.map((p) => p.sha);
  const tree = merge.commit.tree.sha;
  check(
    [base, head, tree].every(sha) &&
      new Set([base, head, tip]).size === 3 &&
      digest(
        JSON.stringify(["kubecmdr/swiftvm-bootstrap/v1", base, head, tree]),
      ) === expected.bootstrap,
  );
  const source = await get("commits/" + head);
  check(
    source.sha === head &&
      signed(source) &&
      owner(source.author) &&
      owner(source.committer) &&
      source.commit.tree.sha === tree,
  );
  const pin = digest(tip);
  if (expected.cleanupBlob !== undefined)
    check(expected.cleanupBlob === cleanupBlob(pin));
  return pin;
}
