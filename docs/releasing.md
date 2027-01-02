# Releasing kubecmdr

The [changelog](../CHANGELOG.md) records dated release notes and pending changes. Preserve the [Windows rebuild history](guides/windows.md) separately from the original tag. Packaging produces Actions artifacts. Publication requires a separate authorized decision.

During a [source-only cutover](guides/publication.md#controlled-source-only-cutover), suspend version preparation, tag pushes and release dispatches. Keep the macOS, Windows and versioned workflows disabled even after ordinary PR checks resume. Re-enabling distribution requires separate clearance for each platform. Use the [read-only Windows signing check](guides/windows.md#check-signing-while-releases-are-locked) to inspect configuration without enabling packaging or opening tag creation. Treat artifact uploads from this public repository as distribution.

## Current GPUI builds

| Platform | What you can check locally | What blocks distribution |
| --- | --- | --- |
| Apple Silicon | Use `npm run bundle:gpui -- --full` for the app or [audit a private DMG](#private-gpui-disk-image). | The direct DMG requires protected signing, notarization, verification and separate release clearance. |
| Windows x64 | Build the [unsigned GPUI executable and installer](guides/windows.md#build-and-verification). | The [Windows review](open-source-policy.md#windows-x64-portable-and-nsis) requires evidence from each build. Distribution is paused pending protected signing and verified tag evidence. |
| Hosted Linux and browser | Test the [standalone image](guides/hosted.md) and [check the compiler records](#hosted-ci-evidence). | Require a [direct image scan](#verify-hosted-downloads) for each architecture and separate publication clearance. |

The version and publication steps below apply once the affected workflows are ready and distribution has been cleared.

## Rehearse release approval offline

Run `node --test scripts/release-manifest.test.mjs` with Node 24.2 or newer in a trusted checkout. The [rehearsal](../scripts/release-manifest.mjs) uses synthetic bytes, simulated public decisions and an in-memory draft. It has no signer, GitHub client or publish operation. Leave all distribution holds, protected signing jobs, native checks and workflow settings in place.

1. The trusted coordinator must check the private run, first attempt, artifact ID and archive digest against independently reviewed inputs. Keep installation credentials on the host. Pass only the authenticated manifest and opaque files to the verifier. Never take approval records from the build. Previews and Linux images stay private.
2. Verify the signed, immutable tag object and commit, platform clearance, independent environment approval and candidate hashes. The fixture models the public Windows OIDC subject with a synthetic profile. It cannot prove Azure issuer continuity, credential isolation or Mac signing and notarization. Keep real credentials out of build guests and artifacts.
3. Use a private, persistent host directory shared by all coordinator processes for one-use approval records. The test uses a fresh temporary directory per scenario. An interrupted attempt consumes its approval. Obtain fresh approval before retrying.
4. Require a separate verified signing receipt and maintainer approval covering the exact final manifest, tag object and notes. Each scenario stages one platform, its binary checksums and notices. Recheck the downloaded draft and approvals. Stop on any mismatch and leave existing drafts and published assets untouched.

This exercise omits live authentication, native signature verification and delivery of the [required dependency evidence](#attach-dependency-evidence). A passing rehearsal grants no distribution clearance.

## Prepare a version PR

In **Actions → Prepare next release → Run workflow**, select `main`. Leave **Next version** blank to list tags without creating a branch. The form shows a snapshot. When adding or removing a `v` tag, update the version input description in the [workflow](../.github/workflows/prepare-release.yml). The [repository tags](https://github.com/dadasco/kubecmdr/tags) and each run summary show the live list.

1. Check that Unreleased contains the intended notes. Enter a higher version such as `0.4.0` or `v0.4.0`. If the current build version still lacks a dated entry, enter that version to propose just the notes.
2. The workflow validates the six version fields and moves the Unreleased notes under the requested version with today's UTC date. It keeps an empty Unreleased heading. It creates `release/version-<run ID>-<attempt>` at the dispatched main commit and writes one GitHub-signed commit there. If main has advanced before branch creation, dispatch again from current main.
3. Open the draft PR from the run summary. Without the optional credential below, follow the comparison link and select **Create draft pull request** against `main`. If the PR request fails, check for an existing PR before using the same link.
4. Review the date and notes, return deferred items to Unreleased, and follow the review steps below. Only merging the PR changes `main`. The workflow never merges, tags or publishes a release.

For automatic draft creation, configure the Actions secret `RELEASE_PR_TOKEN` with a fine-grained token limited to this repository and [Pull requests write access](https://docs.github.com/en/rest/pulls/pulls#create-a-pull-request). Only the final step receives this credential. Branch creation and the commit use the built-in token. Leave the repository-wide setting for Actions to create and approve pull requests disabled.

## Prepare a reviewed PR

1. Follow [Contributing](../CONTRIBUTING.md). Explain visibility in the PR and update Unreleased for user-facing changes. Add or revise a note with at least one new word or number in the rendered Unreleased text, or supply a new dated entry for this version. Reviewers check that the note explains the actual change. Record the maintainer’s decision and any correction reason for automated review. Only correct prior prose with documented review. Preserve the order of historical releases, every version and date, and the [acceptance record](guides/acceptance.md).
2. For a version bump, increase the SemVer in package.json, both package-lock.json versions (top level and root package), src-tauri/Cargo.toml, the kubecmdr-desktop entry in Cargo.lock, src-tauri/tauri.conf.json and the [Windows version resource](../experiments/gpui-pods/assets/desktop.rc) together. The Windows numeric fields use the three version components followed by zero. Keep the full version in the product string. Leave internal crate versions independent. Review lock diffs for unintended dependency changes.
3. In that PR, move the relevant notes to a new unique heading like `## [0.2.1] - YYYY-MM-DD` with the actual release date and concrete changes. Keep `## Unreleased` for later work.
4. Fetch main, install with `npm ci` and compare committed Git objects with `node scripts/release.mjs --base origin/main`. Add `--visible` for user-facing changes and `--correction "reason for reviewed correction"` for historical prose. These inputs model declarations locally and grant no approval. PR CI uses `--structure-only` to validate dates, entries and versions. The planned review App requires a verified maintainer declaration for historical corrections. Until it is active, block merge without documented review. Run the [PR checks](../CONTRIBUTING.md#prepare-a-workstation). Resolve failures before merge.

## Validate the tagged revision

The [Versioned build workflow](../.github/workflows/versioned.yml) starts on a `v*` tag push. It checks the version and changelog, then verifies that GitHub reports a signed annotated tag pointing directly at the checked-out commit. A new tag push must match current main. A manual rebuild retains the original main ancestry check. A version bump in a PR still uses the normal unit checks. After tag validation, three jobs run in parallel.

- The macOS runner checks the frontend, full Rust workspace and authenticated hosted stream. Run `node scripts/parity.mjs --workspace` to check the four required native scenarios in the full workspace output. The stream check uses `node scripts/check-image.mjs --stream-only --workspace` to retain the same Cargo package selection.
- The Windows runner runs `node scripts/parity.mjs --windows` for the combined desktop, local, server, engine, cluster, Google and core suites, including integration tests.
- The hosted job calls the [dependency workflow](../.github/workflows/dependencies.yml). Its protected tag scan requires an independent checkout of the same revision and the [hosted distribution policy](open-source-policy.md#hosted-linux-image-with-gpui). PR and daily results cannot satisfy it.

Both native jobs repeat their package selection with `--private-store` on a disposable runner. This separately exercises the ignored credential-store test and requires an explicit pass. The [native test caches](../CONTRIBUTING.md#native-test-caches) never supply signing inputs. All three jobs must pass before packaging or signing. A macOS distribution hold skips the DMG job and appears in the run summary. Windows has a separate [packaging blocker](guides/windows.md#maintainer-builds).

## Collect release evidence

**Public macOS distribution is on hold.** [PR #199](https://github.com/dadasco/kubecmdr/pull/199) added the direct DMG checks. Keep packaging disabled until the [release environment](#release-environment) passes its protection checks and maintainers separately clear distribution. A passing inventory or private disk image cannot lift this hold. The [direct GPUI DMG decision](open-source-policy.md#direct-apple-silicon-dmg) covers only the exact compiled dependencies and metadata for this channel. Keep the [general Apple holds](open-source-policy.md#cargo-inventory-restrictions) in place.

The [direct DMG preflight](../scripts/gpui-macos-hold.mjs) checks the repository and owner IDs, protected ref, current main checkout, matching tag for a tag push and reviewed file hashes. It rejects PRs and local release commands. Versioned builds also read the DMG workflow status with read-only Actions access. A disabled workflow, missing evidence or unreadable status skips Mac packaging and records the hold in the summary. Check the workflow state and the protected revision before retrying. The deployment checks run again before requesting the release environment.

### Private GPUI disk image

On a controlled Apple Silicon Mac, use the same Cargo home for these commands.

```sh
npm ci
cargo fetch --locked --manifest-path experiments/gpui-pods/Cargo.toml
cargo install cargo-auditable --locked --version '=0.7.8'
node scripts/gpui-macos-audit.mjs --dmg
```

Omit `--dmg` for the preview app alone. Use `--syft-archive PATH` and `--grype-archive PATH` for cached copies of the pinned scanner archives. Compilation uses a fresh directory and runs offline. The scanners may download tools and advisory data. The disk image uses the product name and bundle identifier with an ad hoc signature and no embedded OAuth client. Keep it private and avoid installing it over a production app.

The [audit](../scripts/gpui-macos-audit.mjs) prints a private directory under `target/`. Inspect the following files.

| File | What to verify |
| --- | --- |
| `review.json` | Check the compiler trace, runtime features, executable and notice hashes. For a DMG, confirm the image path and SHA-256. The verifier mounts it read-only and compares every application file with the scanned copy. |
| `app.cdx.json` and `dependencies.cdx.json` | Retain the full Syft inventory. The second inventory also covers build inputs, artwork and additional identifiers from the executable. An identifier grants no rights to use the code. |
| `advisories.json` | Review database dates and findings from both scans, including the [OIDC advisory](guides/oidc-runtime-review.md). Missing scans, ignored matches, unknown results and high or critical findings block this private review. |
| `THIRD-PARTY-NOTICES.txt` and `MPL-SOURCES/` | Check all active packages, both retained licenses where required and the Lucide and Feather credits. Verify `SHA256SUMS` inside the source directory. Keep private assessment notes and inactive source archives out of deliverables. |

### Release environment

Use the following order for a release review.

1. Review the exact revision and its [direct DMG scope](open-source-policy.md#direct-apple-silicon-dmg). Confirm the public release gate and the source-only controls have separate maintainer clearance before changing either. Preserve the underlying Apple inventory records.
2. Check the deployment environment, repository identity and exact ref policies before enabling any workflow. Keep credentials absent until the protections have been tested.
3. On the protected runner, require the matching checkout and successful inventory, candidate, signing, notarization and mounted-image checks in order. Discard failed staging directories with the runner. Start with a fresh checkout on retry.
4. Verify the downloadable image and notices from the same successful run. Retain the final SHA-256, revision and compiler evidence. Complete the [release checks](#attach-dependency-evidence) before publication.


The [public DMG workflow](../.github/workflows/macos-dmg.yml) now builds the full-feature GPUI client with Cargo. Tauri only assembles the macOS app around the compiled binary. Both Cargo locks are fetched. The [full Mac inventory check](../scripts/gpui-macos-inventory.mjs) runs before the OAuth step, and the direct DMG checks run before signing and again against the signed app. The direct DMG preflight runs before requesting the deployment environment and again before installing build tools. Keep source-only workflow restrictions in force. Only manual runs on `main` and matching release tag pushes can use the [Desktop OAuth client](guides/google.md#configure-a-desktop-client) during packaging.

Run `node scripts/gpui-macos-inventory.mjs` after fetching both Cargo locks and installing the locked npm packages. Its optional `--grype-archive PATH` uses the pinned scanner checksum. Inspect the private report under `target/mac-lock-evidence-*/`. An empty `verifiedTargets` list means this step establishes inventory coverage only. Review all five graph hashes, SDK holds, Apple holds and Grype results. Do not upload this directory.

The GPUI release builder requires a fresh staging directory, the matching main or version tag checkout and a valid Desktop OAuth configuration. It checks that Cargo embedded the client, then removes that environment setting from packaging and scanner processes. Pass the candidate digest between job steps independently of the files it protects.

Use the protected `macos-release` environment on a disposable GitHub-hosted Apple Silicon runner. The signing step needs the Developer ID Application certificate and private key in a password-protected PKCS#12 archive. The script imports it into a temporary keychain, signs the app with hardened runtime and timestamps both signatures. The separate notarization step submits the signed DMG to Apple, requires an accepted result, staples the ticket and checks Gatekeeper. See [Apple’s notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow) and [GitHub’s certificate guidance](https://docs.github.com/en/actions/how-tos/deploy/deploy-to-third-party-platforms/sign-xcode-applications).

The private rehearsal, pre-signing check and final verifier all compare the full program by normalizing signatures on disposable copies. Check `programSHA256` alongside the original compiler and final signed hashes. It reruns both scans and compares all mounted application files with the signed app. The upload directory contains the two inventories, advisory results, compiler and release reports, notices and matching MPL sources. Keep Cargo traces, working directories and scanner tools private.

Keep the following values in the protected environment only. The caller supplies no secrets. Do not configure production credentials while packaging is disabled.

| Stage | Environment secrets | Environment variables |
| --- | --- | --- |
| GPUI build | `MACOS_RELEASE_DESKTOP_OAUTH_JSON` | None |
| Developer ID signing | `MACOS_CERTIFICATE_BASE64`, `MACOS_CERTIFICATE_PASSWORD` | `MACOS_TEAM_ID`, `MACOS_SIGNING_IDENTITY` with the full Developer ID Application name |
| Apple notarization | `MACOS_NOTARY_KEY_BASE64` containing the encoded team API private key | `MACOS_TEAM_ID`, `MACOS_NOTARY_KEY_ID`, `MACOS_NOTARY_ISSUER` |
| Verification | None | `MACOS_TEAM_ID` |

Before enabling the workflow, run `node scripts/gpui-macos-environment.mjs` with read access to GitHub. It checks [environment protections](https://docs.github.com/en/rest/deployments/environments#get-an-environment) and [deployment policies](https://docs.github.com/en/rest/deployments/branch-policies#list-deployment-branch-policies). Require an independent reviewer, prevent self-review, disable administrator bypass and allow exactly branch `main` and tag pattern `v*`. The eligibility job uses read-only Actions metadata access without requesting the deployment environment. This check cannot verify credential placement or authorize publication.

**Protect the Mac client before distribution.** The eligibility job checks the exact ref and Apple holds without requesting a deployment environment. The DMG job repeats the hold check and requests `macos-release`. The caller passes no secrets. An environment name in a workflow does not establish protection.

1. Before publication, confirm that an administrator can recover the Desktop client from its approved source. With separate authorization remove the old repository secret `KUBECMDR_DESKTOP_OAUTH_JSON`. Confirm that neither this name nor `MACOS_RELEASE_DESKTOP_OAUTH_JSON` is available through repository or organization secrets. Older workflows may still reference the old name.
2. Keep packaging disabled while the holds remain. Configure `macos-release` with required reviewers, prevent self-review and restrict deployments to the exact `main` branch and protected `v*` tags. Verify rejection of other refs and unapproved deployments before adding credentials. If protection is unavailable, leave the environment empty.
3. After clearance, store `MACOS_RELEASE_DESKTOP_OAUTH_JSON` only in that environment. Approve only the reviewed revision. The GPUI build step maps the value to the local build variable `KUBECMDR_DESKTOP_OAUTH_JSON`. Verify the publisher, client type and release evidence before distribution.

**Configure Google Sign-In for Windows.** After verifying the [Windows signing protections](guides/windows.md), provision `WINDOWS_RELEASE_DESKTOP_OAUTH_JSON` only in `windows-signing` from the same approved Desktop client JSON used for macOS. Keep both copies in sync during rotation. The versioned caller must [pass the secret by name](https://docs.github.com/en/actions/how-tos/reuse-automations/reuse-workflows#using-inputs-and-secrets-in-a-reusable-workflow) and the reusable Windows workflow must declare it. Keep the environment on the signed job and map the secret to `KUBECMDR_DESKTOP_OAUTH_JSON` only in its packaging step. Never inherit all secrets. The signed build validates the client before packaging both executables. Neither the repository nor the organization should supply this secret. Do not copy web credentials or user tokens into the app.

Use local Windows development builds or the unsigned PR rehearsal. The Windows dependency review excludes branch preview uploads. Before tagging, confirm review, signatures, passing checks and the exact merged commit on protected main. Verify rules restrict creation of v* tags to the release actor and block updates and deletion. Stop if protections or evidence are missing. After maintainer authorization, only the [release App](guides/branch-protection.md) may create the signed annotated tag named v followed by the exact product version.

Before creating a tag, run `node scripts/release-proof.mjs --candidate "$APPROVED_SHA"` from the exact clean main checkout using a trusted GitHub CLI identity with read access to contents, checks and PRs. The [read-only proof](../scripts/release-proof.mjs) checks the merged PR, protected main tip, verified signatures, matching trees, release metadata and successful issuer-bound checks completed by merge time. Retain the output and recheck immediately before the release App pushes. Stop on any drift. Require separate proof of the approved signer, the release App installation and effective release rules. This command neither grants authority nor pushes tags. A source-only deployment cannot issue a tag.

The signed PR head selects the review evidence. All candidates require the policy App’s four [mandatory checks](guides/review-operations.md#laptop-check-migration). Historical direct API and Codex Action reviews also require the App’s **OpenAI review** check. For `Review-OpenAI: native`, the verifier reads the [connector summary and receipt](guides/review-operations.md#how-to-verify-a-receipt) through GitHub REST and GraphQL. The CLI identity also needs read access to PR comments and timeline events. The command does not request another review.

For native reviews, the clean receipt and final summary must predate the merge. REST and GraphQL must agree on the merge time. The release verifier permits one head branch deletion strictly after merge. It rejects ambiguous timestamps, earlier deletion, branch restoration, force pushes, base changes and incomplete history. Live PR verification still rejects any head branch deletion. Preserve the review comments and stop if their evidence is unavailable.

Both desktop workflows fetch full history and run `node scripts/release.mjs --tag "$GITHUB_REF_NAME"` for tags. The check verifies the tag resolves to HEAD, main ancestry, matching versions and dated notes. Ancestry alone cannot prove review. Retain the PR, decision, SHA, tag verification, run links, tool versions, dependency reports, notices, SBOMs and hashes privately with the release record.

- For Apple Silicon, verify the checksum and mounted app identity, version, architecture and signature. Test installation and first launch on a clean Mac and disclose signing and notarization limits.
- For [Windows](guides/windows.md), verify both checksums, portable launch, installer version, installed launch and removal on x64.
- Build the [hosted image](guides/hosted.md) from the same commit using `docker build -t kubecmdr:test .`. Record the image ID, scan results and deployment digest before promotion. Verify proxy HTTPS, allowlists, session isolation and sign-out. Repeat local browser and authorized live GKE checks, recording blocked results separately. Never include credentials in evidence.

## Attach dependency evidence

Follow the [third-party policy](open-source-policy.md). Fetch locked dependencies for the scanner on each runner. Use `cargo install cargo-auditable --locked --version '=0.7.8'` on local desktop builders and in the server build stage. Windows CI uses the [checksum-pinned upstream executable](../scripts/ci-tool.mjs) at that version.

### Desktop evidence

**Apple Silicon.** After signing, notarization and stapling, the protected workflow runs `node scripts/gpui-macos-release.mjs verify`. The [verifier](../scripts/gpui-macos-release.mjs) checks the mounted application against the candidate and writes `target/supply/desktop-compiler.json` and `target/supply/report.json`. Check the revision, disk image and notice hashes. The report must name `direct-dmg` as its channel, list only `aarch64-apple-darwin` in `verifiedTargets` and contain no errors. A private `review.json` cannot replace this evidence. The general desktop scanner still blocks Apple targets.

**Windows x64.** The [Windows workflow](../.github/workflows/windows-exe.yml) fetches both locked workspaces. For a tag, verify the [Windows graph and terms](../policy/gpui-intake/windows.json), full lock inventory, credits and distribution scopes before the workflow supplies the Desktop client or logs in to Azure. The former desktop graph remains separate. Keep the existing source-only controls in place.

1. The [builder](../scripts/gpui-windows.mjs) compiles `kubecmdr-gpui` from the GPUI lock with all six workflows enabled. The compiler record binds the revision, build mode, feature set and original executable hash. Keep the private build directory and Cargo output off the download path.
2. Bundle the staged executable with NSIS and follow the [Windows verification steps](guides/windows.md#maintainer-builds). The tagged build receives the Google Desktop client only during compilation. Keep Azure federation restricted to the protected `windows-signing` environment and release tags. Never authorize `windows-preview` for trusted signing.
3. After verification, `node scripts/gpui-windows.mjs finish` checks both download hashes and writes `target/compiler/desktop.json` for the final portable app. Self-signed previews require two matching public certificates. Tag builds reject them.
4. The distribution scan uses `node scripts/supply.mjs --evidence target/compiler --out target/supply --desktop target/windows`. Require auditable `gpui-pods` metadata at `/portable/kubecmdr.exe`, a matching compiler record, the approved graph, complete notices and a clean advisory report. The [scanner](../scripts/windows-supply.mjs) checks the embedded build labels and both CycloneDX reports. Require the final payload and notice hashes, matching revision, channel `windows-portable-nsis`, only `x86_64-pc-windows-msvc` in `verifiedTargets` and zero errors. An unsigned PR run records `windows-pr` with that target in `ciTargets` and an empty `verifiedTargets` list.

### Hosted CI evidence

For same-repository maintainer PRs that touch hosted inputs, inspect the [native AMD64 workflow](../.github/workflows/hosted-amd64.yml). Match the logged head and base revisions to the PR. Check that the Linux x64 runner, Docker daemon and image agree. The workflow compares the Alpine server and embedded browser compiler graphs to the protected base, scans the image by immutable ID and checks the browser credits. Require the final isolated HTTPS probe to pass on that same image.

The job leaves its reports on the disposable runner and publishes no image. A pass applies only to the tested revision. Repeat [direct download verification](#verify-hosted-downloads) for each release image on each architecture.

For hosted verification and script tests install Python 3.11 or later as `python3`. Allow temporary space for a Docker image archive. Use the [dependency workflow](../.github/workflows/dependencies.yml) for untrusted changes. To reproduce the check on a trusted local revision, prepare the candidate and an independent checkout of the protected base in sibling directories. Name the base directory `trusted`. Follow the workflow’s tool installation, locked Cargo fetch and npm inventory steps.

Run the following from the candidate root in a shell that stops on errors. Build one platform at a time, using the same Docker cache for the image and both compiler records. Repeat on arm64 and amd64 with fresh output directories.

```sh
docker build -t kubecmdr:test .
docker build --target evidence -t kubecmdr:evidence .
mkdir -p target
mkdir target/hosted-compiler
id=$(docker create kubecmdr:evidence /bin/false)
docker cp "$id:/server.json" target/hosted-compiler/server.json
docker cp "$id:/wasm.json" target/hosted-compiler/wasm.json
docker rm "$id"
node scripts/check-image.mjs kubecmdr:test
node ../trusted/scripts/supply.mjs --policy ../trusted/policy/dependencies.json \
  --hosted kubecmdr:test --evidence target/hosted-compiler --out target/hosted-ci
```

Check `target/hosted-ci/runtime.json` against the immutable image ID, platform manifest and server checksum. In `report.json`, expect zero errors, the matching Linux musl target and `wasm32-unknown-unknown` in `ciTargets`, and an empty `verifiedTargets` list. Keep the [hosted CI evidence](open-source-policy.md#hosted-gpui-transition-checks) private.

### Distribution checklist

Check the [filtered root](open-source-policy.md#exclude-media-types), graph checksums and compiler inventories. Verify the mounted DMG contains the same app as the staged directory and inspect the installed Windows payload as well as both downloads. Never attach build caches, raw compiler logs, SDK contents or dependency source exports outside the reviewed source kits.

Use a fresh output directory for each scan. When the payload includes MPL packages, ship the complete `MPL-SOURCES` folder alongside the notices. Verify its SHA256SUMS against the archives after downloading each release bundle. If any covered source differs from the original crate, stop and prepare the actual corresponding source before distribution.

Include the successful distribution evidence with each matching download, including both Windows packages. Check the dependency and artifact CycloneDX files, `THIRD-PARTY-NOTICES.txt` and `report.json`. Bind them to the verified payload checksums or image digest. Retain failures privately and stop the release on any missing evidence or unresolved blocker.

## Verify hosted downloads

**Public downloads remain on hold.** The [hosted decision](open-source-policy.md#hosted-linux-image-with-gpui) permits verification and private staging. It does not enable release workflows or authorize an upload. The CI and direct image checks require the [reviewed ES module builder and Dockerfile](open-source-policy.md#hosted-gpui-transition-checks) together. For the next version, review both sets of hashes first. Land the exact PR comparison on main before opening the version PR. In the version PR, remove that temporary comparison and pin only the new inputs in both decisions. Repeat the compiler and payload checks before tagging.

For each architecture, use a clean trusted checkout. Follow [hosted CI evidence](#hosted-ci-evidence) through the image test, then run the following command locally with a fresh output directory.

```sh
node scripts/supply.mjs --prepare --hosted kubecmdr:test \
  --evidence target/hosted-compiler --out target/hosted-download
```

Local preparation optionally accepts `--archives DIRECTORY` containing the pinned Syft and Grype release archives and all six original Debian source files under their upstream filenames. All checksums and advisory checks still apply. Use a fresh directory for every attempt. Keep the scanner cache outside the download directory.

Inspect `report.json` for channel `hosted-direct-image`, the current revision, matching image ID, four advisory database records, zero errors and exactly the matching musl target and `wasm32-unknown-unknown` in `verifiedTargets`. Compare `browser.cdx.json` and `BROWSER-NOTICES.txt` with the compiler evidence. The tag job checks the image for its runner architecture and stages evidence only. A second architecture needs its own build and scan. Keep the full browser lock report and inactive source archives private.

1. Confirm that preparation created the matching manifest and image archive. Stop if any blockers remain.
2. Record the printed manifest SHA-256 and the immutable image ID from `runtime.json` in the signed release evidence before staging. Inspect the complete source, build and installation instructions. Confirm that the independent Debian components remain separate from the application. Check the [distribution terms](open-source-policy.md#hosted-debian-source-and-notice-requirements). Verify that `DEBIAN-SOURCES`, `MPL-SOURCES`, notices, inventories, checksums and `image.tar` are all present.
3. With authorization, stage the entire directory unchanged at one HTTPS location. Provide recipients direct access to the manifest, notices and source instructions alongside the image. Run `node scripts/hosted-delivery.mjs --url "$DOWNLOAD_DIRECTORY/" --sha256 "$RECORDED_SHA256" --image "$IMAGE_ID"` against the recipient path before promotion. Use the independently recorded values. The checker rejects redirects, inaccessible files, changed bytes and mismatched platforms. Keep the download path immutable and retain the verification result.
4. Stop on any failure. A registry-only or other delivery method needs its own approved verification before use. This process performs no upload. Publication still needs separate authorization.

## Recover

Stop distribution on any mismatch. Preserve failing runs and checksums, notify maintainers and use [private reporting](../SECURITY.md) for suspected compromise. Restore the last verified image by digest or reinstall a verified prior desktop build. Recheck startup and access. Fix through a fresh reviewed PR and issue a higher version for a tagged defect. Never move or delete an existing tag.
