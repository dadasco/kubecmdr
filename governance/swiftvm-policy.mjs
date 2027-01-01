// Reviewed on protected main. No PR, environment variable or API response
// can turn on the new route or choose the expected private revision.
export const hostedBlob = "bdfc4520107585c067caab4fcd810421e609ef8b";
export const swiftBlob = "e3e662c84ecd5061708c12fbb71e3fba35200b52";
export const parityPath = ".github/workflows/parity.yml";

// Use exactly one mode in protected code. See branch-protection.md for
// the bootstrap commitment and the two named, single-change PRs.
// Permanent mode uses only the SHA-256 digest of the private commit ID.
export const swiftPolicy = Object.freeze({
  bootstrap: "461b08cbaad6a4af667e58b582d34a6cd483d339d3550a7a4acb8709af1a6f85",
  transitionBranch: "codex/swiftvm-parity-1231",
  cleanupBranch: "codex/swiftvm-pin-1231",
});

function requireSigned(value) {
  if (!value) throw Error("Unverified SwiftVM transition");
}

export function requireSignedHistory(diff, rev, count) {
  requireSigned(
    Number.isSafeInteger(count) &&
      count > 0 &&
      diff.status === "ahead" &&
      diff.merge_base_commit.sha === rev.baseSha &&
      diff.total_commits === count &&
      diff.commits.length === count &&
      count <= 100 &&
      diff.commits.at(-1)?.sha === rev.headSha &&
      new Set(diff.commits.map((c) => c.sha)).size === count &&
      diff.commits.every(
        (c) =>
          [c.author, c.committer].every(
            (a) => a?.id === 152498 && a.type === "User",
          ) &&
          c.commit.verification.verified === true &&
          typeof c.commit.message === "string" &&
          !/co-authored-by\s*:/i.test(c.commit.message),
      ),
  );
}

export function validateSwiftPolicy(policy) {
  const branch = (value) =>
    typeof value === "string" &&
    value.length > 0 &&
    value !== "main" &&
    !/^cla-integration\//i.test(value);
  const digest = (value) =>
    typeof value === "string" && /^[a-f0-9]{64}$/.test(value);
  if (Object.hasOwn(policy, "bootstrap")) {
    requireSigned(
      Object.keys(policy).length === 3 &&
        digest(policy.bootstrap) &&
        branch(policy.transitionBranch) &&
        branch(policy.cleanupBranch) &&
        policy.transitionBranch !== policy.cleanupBranch,
    );
  } else {
    requireSigned(
      digest(policy.controller) &&
        (Object.keys(policy).length === 1 ||
          (Object.keys(policy).length === 2 &&
            branch(policy.transitionBranch))),
    );
  }
}

// The same signed route applies before publication and at final verification.
// A mixed pair is only valid for a single forward change on the named branch.
export async function swiftRoute(api, rev, policy) {
  validateSwiftPolicy(policy);
  requireSigned(rev.repoId === 1493706001 && rev.sourceRepoId === rev.repoId);
  const pr = await api("pulls/" + rev.prNumber);
  requireSigned(
    pr.number === rev.prNumber &&
      pr.user.id === 152498 &&
      pr.user.type === "User" &&
      pr.state === "open" &&
      pr.merged === false &&
      pr.draft === false &&
      pr.mergeable === true &&
      pr.base.repo.id === rev.repoId &&
      pr.base.ref === "main" &&
      pr.base.sha === rev.baseSha &&
      pr.head.repo.id === rev.repoId &&
      pr.head.sha === rev.headSha &&
      typeof pr.head.ref === "string" &&
      pr.head.ref.length > 0 &&
      !pr.head.ref.toLowerCase().startsWith("cla-integration/") &&
      typeof pr.merge_commit_sha === "string" &&
      /^[a-f0-9]{40}$/.test(pr.merge_commit_sha) &&
      (rev.merge === undefined || rev.merge === pr.merge_commit_sha),
  );
  const diff = await api("compare/" + rev.baseSha + "..." + rev.headSha);
  requireSignedHistory(diff, rev, pr.commits);
  const [base, head] = await Promise.all(
    [rev.baseSha, rev.headSha].map(async (sha) => {
      const file = await api("contents/" + parityPath + "?ref=" + sha);
      requireSigned(file.type === "file" && file.path === parityPath);
      return file.sha;
    }),
  );
  requireSigned(head === swiftBlob);
  if (base !== swiftBlob) {
    requireSigned(
      base === hostedBlob &&
        policy.transitionBranch === pr.head.ref &&
        pr.commits === 1 &&
        diff.files.length === 1 &&
        diff.files[0].filename === parityPath &&
        diff.files[0].status === "modified" &&
        diff.files[0].sha === swiftBlob,
    );
  }
  let pin = policy.controller;
  if (policy.bootstrap) {
    pin = { bootstrap: policy.bootstrap };
    if (base === swiftBlob) {
      requireSigned(
        policy.cleanupBranch === pr.head.ref &&
          pr.commits === 1 &&
          diff.files.length === 1 &&
          diff.files[0].filename === "governance/swiftvm-policy.mjs" &&
          diff.files[0].status === "modified" &&
          typeof diff.files[0].sha === "string" &&
          /^[a-f0-9]{40}$/.test(diff.files[0].sha),
      );
      pin.cleanupBlob = diff.files[0].sha;
    }
  }
  return { base, merge: pr.merge_commit_sha, pin };
}
