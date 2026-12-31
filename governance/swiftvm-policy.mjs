// Reviewed on protected main. No PR, environment variable or API response
// can turn on the new route or choose the expected private revision.
export const hostedBlob = "bdfc4520107585c067caab4fcd810421e609ef8b";
export const swiftBlob = "2932231557771378f0d40ecd0134feec203b266e";
export const parityPath = ".github/workflows/parity.yml";

// At cutover replace null with Object.freeze({ controller, transitionBranch }).
// controller is SHA-256 of the reviewed private commit ID without a newline.
// Remove transitionBranch after the single workflow replacement.
export const swiftPolicy = null;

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

// The same signed route applies before publication and at final verification.
// A mixed pair is only valid for a single forward change on the named branch.
export async function swiftRoute(api, rev, policy) {
  requireSigned(
    typeof policy?.controller === "string" &&
      /^[a-f0-9]{64}$/.test(policy.controller) &&
      rev.repoId === 1493706001 &&
      rev.sourceRepoId === rev.repoId,
  );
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
  return { base, merge: pr.merge_commit_sha };
}
