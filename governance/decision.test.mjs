import test from "node:test";
import assert from "node:assert/strict";
import { solo, externalApproved } from "./fixtures.mjs";
import { decide } from "./decision.mjs";

test("signed maintainer work needs no separate agreement", () =>
  assert.deepEqual(decide(solo), []));
test("an independent approval cannot lift the external hold", () =>
  assert.ok(
    decide(externalApproved).includes("External contributions remain on hold."),
  ));
test("ignores inherited base commits", () =>
  assert.deepEqual(
    decide({
      ...solo,
      commits: [{ sha: solo.baseSha, inherited: true }, ...solo.commits],
    }),
    [],
  ));
function deny(name, fixture, mutate) {
  test(name, () => {
    const s = structuredClone(fixture);
    mutate(s);
    assert.ok(decide(s).length);
  });
}
for (const [name, mutate] of Object.entries({
  incomplete: (s) => delete s.complete,
  unknownIdentity: (s) => (s.identities[0].verified = false),
  missingCommit: (s) => (s.commits = []),
  unverified: (s) =>
    s.commits.unshift({
      ...s.commits[0],
      sha: "c".repeat(40),
      verified: false,
    }),
  staleBranch: (s) => (s.current = false),
  reused: (s) => (s.merged = [[1, s.name]]),
  ambiguous: (s) => (s.competing = [externalApproved]),
  coauthor: (s) => (s.externalCoauthors = [42]),
  mixed: (s) => (s.commits[0].coauthors = [42]),
  unknownBot: (s) => (s.identities[0].type = "bot"),
  objection: (s) => (s.objections = ["changes requested"]),
  expired: (s) => (s.automated.expiresAt = s.now),
  forged: (s) => (s.automated.verified = false),
  wrongPR: (s) => s.automated.prNumber++,
  missingImpact: (s) => (s.impact.documentation = " "),
  visibleWithoutNotes: (s) => (s.impact.visible = true),
  lockMismatch: (s) => (s.release.head.lock = "0.1.0"),
  failed: (s) => (s.checks[0].conclusion = "failure"),
  skipped: (s) => (s.checks[1].conclusion = "skipped"),
  oldBase: (s) => (s.checks[2].baseSha = "c".repeat(40)),
  unitTestsRequired: (s) =>
    (s.checks = s.checks.filter((c) => c.name !== "unit-tests")),
  dependenciesRequired: (s) =>
    (s.checks = s.checks.filter((c) => c.name !== "dependencies")),
  duplicate: (s) => s.checks.push(s.checks[0]),
  wrongSource: (s) => s.checks[1].sourceRepoId++,
}))
  deny(name, solo, mutate);
for (const [name, mutate] of Object.entries({
  externalSubmitter: (s) => (s.authorId = 42),
  externalCommit: (s) => (s.commits[0].authorId = 42),
  externalBot: (s) => {
    s.identities[1].type = "bot";
    s.commits[0].authorId = 42;
    s.approvedBots = [42];
  },
  maintainerFork: (s) => {
    for (const item of [s, s.impact, s.automated, ...s.checks])
      item.sourceRepoId = 2;
  },
  retiredEvidence: (s) => {
    s.authorId = 42;
    s.cla = { enabled: true, receipts: [{ id: 42, verified: true }] };
  },
}))
  deny(name, solo, mutate);
test("malformed snapshots fail closed", () => {
  for (const s of [
    null,
    {},
    { ...solo, checks: null },
    { ...solo, identities: [null] },
  ])
    assert.ok(decide(s).length);
});
deny("unresolved review on solo PR", solo, (s) =>
  s.reviews.push({
    reviewerId: 42,
    state: "CHANGES_REQUESTED",
    dismissed: false,
  }),
);
for (const [name, review] of Object.entries({
  missingState: { reviewerId: 42, dismissed: false },
  unknownState: { reviewerId: 42, dismissed: true, state: "UNKNOWN" },
  missingReviewer: { dismissed: false, state: "COMMENTED" },
  missingDismissal: { reviewerId: 42, state: "COMMENTED" },
  inconsistentDismissal: {
    reviewerId: 42,
    state: "DISMISSED",
    dismissed: false,
  },
}))
  deny(name, solo, (s) => s.reviews.push(review));
test("comments and dismissed objections allow solo review", () => {
  assert.deepEqual(
    decide({
      ...solo,
      reviews: [
        { reviewerId: 42, state: "COMMENTED", dismissed: false },
        { reviewerId: 43, state: "CHANGES_REQUESTED", dismissed: true },
      ],
    }),
    [],
  );
});

test("even the original PR cannot substitute absence evidence for the base changelog", () => {
  const s = structuredClone(solo);
  for (const item of [s, s.impact, s.automated, ...s.checks])
    Object.assign(item, {
      repoId: 1493706001,
      sourceRepoId: 1493706001,
      prNumber: 19,
    });
  s.release.base.changelog = "";
  s.release.base.changelogAbsence = {
    verified: true,
    baseSha: s.baseSha,
    path: "CHANGELOG.md",
    source: "git-tree",
  };
  s.release.head.changelog +=
    "\n## [0.2.0] - 2026-12-13\nDesktop downloads.\n## [0.1.0] - 2026-12-12\nFirst release.";
  assert.ok(decide(s).includes("Missing changelog."));
});
for (const side of ["base", "head"])
  deny(
    "missing " + side + " changelog",
    solo,
    (s) => (s.release[side].changelog = ""),
  );
test("historical edits require a verified maintainer reason", () => {
  const s = structuredClone(solo);
  s.release.head.changelog += "\n## [0.2.0] - 2026-12-13\nDesktop downloads.";
  s.release.base.changelog = s.release.head.changelog;
  s.release.head.changelog += " Updated text.";
  assert.ok(decide(s).length);
  s.impact.correction = "Correct platform details";
  assert.deepEqual(decide(s), []);
  s.impact.verified = false;
  assert.ok(decide(s).length);
});
