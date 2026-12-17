# Reviewing contribution rights

The [contribution policy](../../CLA.md) follows [GitHub’s repository-license default](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service#6-contributions-under-repository-license). The former CLA proposal is retired. Do not request comments, signatures, employer documents or a separate check for assent. No CLA service is needed.

## External merge hold

The policy App accepts only signed maintainer work from this repository. A license notice does not grant merge permission. Do not bypass the hold by copying a patch onto a maintainer branch or stripping authorship. External authors, co-authors, bots and forks remain blocked. An approval from a maintainer cannot lift that restriction.

Before proposing a change to the hold, review these questions separately.

- Does Dadasco have the necessary rights for the intended distribution, including any commercial terms outside the [repository license](../../LICENSE)? Do not infer a separate commercial relicensing grant from a GitHub submission.
- Are all authors and third-party materials accounted for under the [dependency and attribution policy](../open-source-policy.md)? Resolve unclear ownership before accepting the work.
- Can external changes undergo isolated CI, independent maintainer approval, automated review and the same [protected merge checks](branch-protection.md)? Test these controls before a separately authorized policy PR.

## Verify the hold

Run `node --test governance/decision.test.mjs governance/app.test.mjs governance/production.test.mjs`. The tests cover the signed maintainer path and rejection of external work even with stale CLA configuration. No acceptance records are read. Keep the [review policy](review-operations.md) and its four required checks in place.
