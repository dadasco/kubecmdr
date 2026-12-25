// Create one immutable ownership record. This job has no grant or merge capability.
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFile } from "node:fs/promises";
import { approved, opening } from "./cla-activation.mjs";
import { probeRecovery, treePin } from "./cla-access.mjs";
import { checkMain, intakeAdapter } from "./cla-intake.mjs";
import { githubCall } from "./cla-withdrawal.mjs";
import {
  requireEvidence as check,
  attachReviewReads,
} from "./installation.mjs";
import { id, revision } from "./github.mjs";
import { liveSource } from "./cla-live-source.mjs";
import { linkedAuthor } from "./cla-integration.mjs";
import { checkedRows } from "./cla-coordinator.mjs";
import { liveParity } from "./parity-proof.mjs";
import { withStorage } from "./cla-storage.mjs";
import { decisionKey, custodianSource } from "./cla-custodian.mjs";
import { checkComment } from "./cla-comment.mjs";
import { coverageResolver } from "./cla-issuer.mjs";

const hash = (data) => createHash("sha256").update(data).digest("hex");
const root = "/repos/dadasco/kubecmdr/";
const path = ".github/workflows/cla-provision.yml";
export function provisionMessage({ run, issued, source, target, decision }) {
  return Buffer.from(
    JSON.stringify([
      "kubecmdr/cla-provision/v1",
      run,
      issued,
      revision(source),
      revision(target),
      hash(JSON.stringify(decision)),
    ]),
  );
}
export async function provisionInput(env, now, anchor = treePin) {
  const encoded = env.CLA_PROVISION;
  check(
    typeof encoded === "string" &&
      encoded.length <= 32768 &&
      /^[\w-]+$/.test(encoded),
  );
  const input = JSON.parse(Buffer.from(encoded, "base64url").toString());
  const { run, issued, decision, repositoryId, tip, signer, text, signature } =
    input;
  const source = revision(input.source),
    target = revision(input.target);
  check(
    run === env.GITHUB_RUN_ID &&
      typeof run === "string" &&
      id(Number(run)) &&
      String(Number(run)) === run &&
      id(issued) &&
      issued <= now &&
      now - issued < 900000 &&
      source.repoId === 1493706001 &&
      source.sourceRepoId !== source.repoId &&
      target.repoId === source.repoId &&
      target.sourceRepoId === target.repoId &&
      source.prNumber !== target.prNumber &&
      source.baseSha === env.GITHUB_SHA &&
      target.baseSha === source.baseSha &&
      new Set([source.baseSha, source.headSha, target.headSha]).size === 3 &&
      Buffer.from(
        JSON.stringify({
          run,
          issued,
          source,
          target,
          decision,
          repositoryId,
          tip,
          signer,
          text,
          signature,
        }),
      ).toString("base64url") === encoded &&
      hash(
        JSON.stringify([
          "kubecmdr/cla-custodian/v1",
          repositoryId,
          tip,
          signer,
          text,
        ]),
      ) === anchor,
  );
  const pub = createPublicKey({
    key: Buffer.from(text, "base64"),
    format: "der",
    type: "spki",
  });
  const sig = Buffer.from(signature, "base64url");
  check(
    pub.asymmetricKeyType === "ed25519" &&
      sig.length === 64 &&
      sig.toString("base64url") === signature &&
      verify(null, provisionMessage(input), pub, sig),
  );
  const bytes = Buffer.from(JSON.stringify(decision));
  const digest = decisionKey(source, approved);
  const snapshot = await custodianSource({
    policy: approved,
    now: () => now,
    currentDigest: async () => hash(bytes),
    readObject: async () => bytes,
  })(source);
  const [row] = snapshot.decisions;
  check(
    snapshot.people.length === 1 &&
      row.id === linkedAuthor &&
      row.organizationId === null &&
      row.acceptancePR === source.prNumber &&
      row.acceptedAt >= snapshot.createdAt &&
      row.acceptedAt <= issued &&
      row.expiresAt === snapshot.validUntil &&
      snapshot.validUntil <= issued + 86400000,
  );
  return { source, target, bytes, digest, snapshot, issued };
}

export async function requireProvisionRun(env, call) {
  const run = env.GITHUB_RUN_ID,
    role = env.GITHUB_JOB;
  check(
    ["before", "provision", "after"].includes(role) &&
      env.GITHUB_WORKFLOW_REF ===
        "dadasco/kubecmdr/" + path + "@refs/heads/main" &&
      env.GITHUB_REF === "refs/heads/main" &&
      env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
      env.GITHUB_RUN_ATTEMPT === "1" &&
      env.GITHUB_ACTOR_ID === "152498" &&
      env.GITHUB_REPOSITORY_ID === "1493706001" &&
      /^[1-9]\d{0,15}$/.test(run) &&
      env.CLA_PROVISION_ENABLED === "true" &&
      env.CLA_INTEGRATION_REVIEW === "true" &&
      env.CLA_COLLECTION_ENABLED === "true" &&
      !env.CLA_EXTERNAL_ENABLED,
  );
  await checkMain(env, call);
  const route = root + "actions/runs/" + run;
  const r = await call(route);
  check(
    String(r.id) === run &&
      r.path === path &&
      r.status === "in_progress" &&
      r.event === "workflow_dispatch" &&
      r.head_branch === "main" &&
      r.head_sha === env.GITHUB_SHA &&
      r.run_attempt === 1 &&
      r.actor.id === 152498 &&
      r.triggering_actor.id === 152498 &&
      r.repository.id === 1493706001 &&
      r.head_repository.id === 1493706001,
  );
  const seen = new Set();
  for (const entry of await call(route + "/approvals")) {
    check(entry.state === "approved" && entry.user.id === 152498);
    for (const e of entry.environments) {
      check(
        (e.name === "cla-reader" && e.id === 31202630341) ||
          (e.name === "cla-intake" && e.id === 31202628643),
      );
      seen.add(e.name);
    }
  }
  check(
    seen.has("cla-reader") && (role === "before" || seen.has("cla-intake")),
  );
}

// Every stage authenticates the same signed instruction independently.
// No reusable record or private value crosses a job output.
export async function provisionStage(
  role,
  packet,
  { checkCurrent, read, insert, now },
) {
  check(["before", "provision", "after"].includes(role));
  const { digest, bytes, issued, snapshot } = packet;
  async function fresh() {
    await checkCurrent();
    const t = now();
    check(
      id(t) && t >= issued && t - issued < 900000 && t < snapshot.validUntil,
    );
  }
  await fresh();
  if (role === "provision") await insert(digest, bytes);
  if (role !== "before") check((await read(digest)).equals(bytes));
  await fresh();
}

export async function provisionJob(env, call) {
  const writing = env.GITHUB_JOB === "provision";
  await requireProvisionRun(env, call);
  const [terms, notice, record] = await Promise.all(
    ["CLA.md", "docs/contributor-privacy.md", "docs/cla-activation.md"].map(
      (file) => readFile(file),
    ),
  );
  check(opening(env.CLA_COLLECTION_ENABLED, terms, notice, record, Date.now()));
  const packet = await provisionInput(env, Date.now());
  const { source, target, snapshot } = packet;
  const api = attachReviewReads((p) => call(root + p), call, 1493706001);
  const observe = liveSource(call, source, target);
  async function current() {
    await requireProvisionRun(env, call);
    const data = await observe();
    check(data.approval.state === "CODEX_VERIFIED");
    const parity = await liveParity(api, target);
    checkedRows(
      target,
      await api(
        "commits/" + target.headSha + "/check-runs?filter=all&per_page=100",
      ),
      parity,
    );
    const threads = await api.threads(target.prNumber);
    check(
      threads.headRefOid === target.headSha &&
        threads.baseRefOid === target.baseSha &&
        threads.reviewThreads.totalCount ===
          threads.reviewThreads.nodes.length &&
        threads.reviewThreads.nodes.every((t) => t.isResolved === true),
    );
  }
  async function suspended() {
    await probeRecovery(env, "window");
    await probeRecovery(env, "custodian");
    await probeRecovery(env, "window");
  }
  if (!writing) await suspended();
  await withStorage(
    writing ? "provision" : "reader",
    env,
    async (store, read, _, insert) => {
      const adapter = intakeAdapter({
        policy: approved,
        terms,
        notice,
        now: Date.now,
        call,
        store,
      });
      async function recheck() {
        await current();
        await coverageResolver({
          call,
          now: Date.now,
          readDecisions: async () => snapshot,
        })(source);
        const [row] = snapshot.decisions;
        checkComment(
          await adapter.readComment(
            row.id,
            row.revision,
            row.commentId,
            row.acceptancePR,
          ),
          row,
          approved.collectionAt,
        );
        await checkMain(env, call);
      }
      await provisionStage(env.GITHUB_JOB, packet, {
        checkCurrent: recheck,
        read,
        insert,
        now: Date.now,
      });
    },
  );
  if (!writing) await suspended();
  await requireProvisionRun(env, call);
}
if (import.meta.main)
  try {
    await provisionJob(process.env, githubCall(process.env));
    console.log(
      "Private provisioning stage verified. No authorization issued.",
    );
  } catch {
    console.error(
      "Stop. Keep grants suspended and reconcile privately before any further attempt.",
    );
    process.exitCode = 1;
  }
