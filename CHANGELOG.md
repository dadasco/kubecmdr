# kubecmdr changelog

## Unreleased

- Check the [reviewed browser inputs](docs/open-source-policy.md#hosted-gpui-transition-checks) during the SwiftVM Linux packaging step for PR #219. Release inputs stay pinned.

- Check the [GPUI browser builder and Dockerfile](docs/open-source-policy.md#hosted-gpui-transition-checks) together in PRs. Reject partial updates and keep the current release inputs pinned.

- Prepared the [SwiftVM transition](docs/guides/branch-protection.md#swiftvm-cutover-and-rollback) for signed maintainer builds. The review App verifies the private merge, three original jobs and signed cleanup receipts. The transition keeps the native Windows x64 check and all release holds.

- Added [rehearsal and recovery instructions](docs/guides/review-operations.md#swiftvm-rehearsal) and regression tests for stale controller pins, partial workflow changes and duplicate results.

- Open volume windows through one GPUI path. Test that the window receives only its ticket and display fields, keeping the original offer and consumer details in the parent.

- Remove the root Vite test configuration. Only browser tests that need a DOM start jsdom. The [GPUI browser build](docs/frontend-guide.md) still checks direct and nested tool imports.

- Use the compiled [Rust browser rules](docs/frontend-guide.md#host-lifecycle) to restrict commands and subscriptions by session mode and enabled features. Reject paged requests outside resource lists.

- Remove the obsolete browser model and mock desktop host. Exercise Flux relationships and stale volume reads through the [GPUI browser transport](docs/frontend-guide.md#host-lifecycle).

## [0.3.4] - 2026-12-31

- Check the [CLA merge restriction](docs/guides/branch-protection.md#check-the-live-settings) alongside the release tag and main protections. Release checks now reject a missing or replaced ruleset, an unexpected merge exception or a rule that no longer applies to main.

- Test the [hosted image on native Linux AMD64](docs/releasing.md#hosted-ci-evidence) before release. The PR check requires an x86_64 runner and Docker daemon, matches the server and embedded GPUI browser to the approved compiler graphs and tests HTTPS on the same image. Public downloads remain paused.

- Check the [hosted build inputs](docs/open-source-policy.md#hosted-gpui-transition-checks) as a complete set during the 0.3.4 version update. Reject partially updated manifests and lockfiles.

- Check the [hosted Linux image and embedded GPUI browser](docs/releasing.md#verify-hosted-downloads) against separate ARM64 and AMD64 compiler records. Private preparation now verifies browser notices, package inventories, source archives and advisories before sealing a download. Public distribution remains paused.

- The [maintainer merge check](docs/guides/cla-review.md#protected-maintainer-merges) can verify the hosted Linux AMD64 job alongside the six required checks. It stops if the AMD64 job changes or disappears during verification.

- Check the [Windows GPUI dependencies](docs/open-source-policy.md#windows-x64-portable-and-nsis) against the compiler, portable executable and installer. The portable app now lists the product name and release version in Windows file properties. The unsigned Windows PR test checks those fields, credits and advisories. Public downloads remain paused.

- The [daily laptop check](docs/guides/review-operations.md#laptop-check-migration) now reads the two hosted GPUI targets from the CI report and requires an empty distribution target list.

- Migrate [Windows x64 packaging](docs/guides/windows.md#maintainer-builds) to native GPUI. Test the unsigned portable app and NSIS installer on the hosted Windows runner. Public downloads remain on hold.

- Updated the [GPUI build guide](README.md#develop) for desktop and browser users. The [forwarding instructions](README.md#forward-a-tcp-port) now cover Windows x64 as well as macOS and local web.

- Run the full GPUI suite inside the existing native PR checks on macOS and Windows. Keep the protected workflow definition unchanged.

- Limit the Apple distribution exception to verified GPUI disk images for Apple Silicon. Skip Mac packaging when the release workflow is disabled or its status cannot be verified.

- The direct DMG review accounts for eight compiled Apple dependencies and checks that WebKit and the Objective-C exception helper stay absent.

- The [macOS release workflow](docs/releasing.md#release-environment) now builds GPUI with Cargo. It checks GitHub deployment protections and the full dependency inventory before credential use, separates Developer ID signing from notarization and verifies the mounted app against compiler output. Public packaging remains on hold.
- The [Mac inventory check](docs/open-source-policy.md#direct-apple-silicon-dmg) checks all five platform graphs and verifies the application, GPUI and SDK records separately. It keeps distribution approvals unchanged.
- The [private GPUI disk image check](docs/releasing.md#private-gpui-disk-image) builds an Apple Silicon app, checks its 385 runtime entries against the compiler, verifies the mounted app and scans both inventories for advisories. It stages the Lucide and Feather credits, package notices and matching MPL sources.
- The [direct DMG review](docs/open-source-policy.md#direct-apple-silicon-dmg) records 23 compiled Apple dependencies, 104 GPUI runtime versions and 21 build-only versions. It also checks that 56 identifiers reported by Syft and 17 additional build identifiers stay out of both dependency graphs and all compiler units. Public release remains on hold.
- The [internal macOS check](experiments/gpui-pods/README.md#check-a-native-desktop-build) verifies all 23 approved versions and 26 compiler units for development and testing on controlled Apple Silicon Macs. It checks the original archives, enabled features and complete notice blocks. [Distribution restrictions](docs/open-source-policy.md#internal-macos-development) remain in force.
- The GPUI notice report now verifies shared Apple credits and preserves the platform code’s Chromium, Ghostty, Slug, display-link and keyboard inspector terms.
- The [desktop dependency check](experiments/gpui-pods/README.md#check-a-native-desktop-build) compares Cargo compiler output with the locked GPUI graph on Windows x64 and Apple Silicon. It verifies the source archive and flags intact GPUI example images and test fonts in the executable.
- All 738 locked GPUI dependencies now have [intake records](docs/open-source-policy.md#gpui-preview-intake), including 277 GPUI-specific decisions and 17 separate SDK holds. Windows and browser have no missing entries. The [distribution report](experiments/gpui-pods/tests/parity.md#distribution-checks) lists the remaining macOS blockers.
- The [GPUI build checks](experiments/gpui-pods/README.md#check-dependency-intake) reject activation of the 18 GPUI inventory-only packages and feature changes to five library-only versions before compiling. The private report checks archived declarations, credits and supplemental notices, keeping held evidence separate from approvals.
- The GPUI notice generator requires the AOM patent text for all four media packages. It preserves punctuation in the Windows-1252 patent file from `rav1e` 0.8.1 and rejects malformed UTF-8 in other supplemental notices.
- Updated the [performance check](experiments/gpui-pods/tests/parity.md#reproduce) to run the four-size GPUI matrix without the removed React client.

- Removed obsolete npm credits and notices from the active catalog. The catalog check flags entries left behind when packages are removed.

- The dependency check now verifies the GPUI browser fonts, their original notices and the renamed Inter subset against the recorded source and file hashes.

- The [hosted image](docs/guides/hosted.md#test-the-standalone-gpui-image) now embeds the full GPUI browser client. The root Dockerfile verifies the new compiler trace, the GPUI lock and the embedded module. The old model-only WebAssembly crate and separate preview Dockerfile have been removed.

- GPUI replaces the React client on macOS, Windows and the web. Use `npm run dev` for native development and `npm run build:web` before starting the server. Both builds enable the full feature set. Removed the comparison applications and retained the static icon licenses.

- The local and hosted servers now serve GPUI at the root and embed one browser module. Existing GPUI links and sign-in callbacks still work.

- Added [hosted GPUI transition checks](docs/open-source-policy.md#hosted-gpui-transition-checks). Windows and macOS now test rejection of linked build inputs. The approval covers only the reviewed CI inputs and leaves distribution blocked.

- The [GPUI inventory](experiments/gpui-pods/README.md#review-the-full-dependency-inventory) can now verify archive declarations and collect the original MPL-2.0 sources for private review.

- Added an [offline notice check](experiments/gpui-pods/README.md#inspect-preview-notices) for reviewed GPUI crates. It reads the verified archives directly and includes author lists, asset licenses, supplemental credits and nested notices.

- Include the shared runtime dependency policy when building the hosted web client in Docker.

- Added a [private dependency inventory](experiments/gpui-pods/README.md#review-the-full-dependency-inventory) for the GPUI preview. It checks every locked registry archive and distinguishes desktop and browser build dependencies. The [macOS guide](experiments/gpui-pods/README.md#trace-macos-platform-dependencies) shows how to trace the bindings required for rendering and notifications.

- Added a [GPUI window check](experiments/gpui-pods/tests/parity.md#desktop-window-check) for keyboard navigation and wide and compact desktop layouts on macOS and Windows.

- Native PR checks on Windows and macOS now exercise the GPUI client with optional actions disabled and with all six features enabled.

- Standard Windows, macOS and local web builds include [TCP forwarding](experiments/gpui-pods/README.md#optional-port-forwarding). Hosted web keeps it disabled.

- Updated [fork review requirements](docs/guides/cla-review.md#source-review-policy) for sole maintainer contributions through the linked account. Independent human approval remains mandatory for other contributors.

- Added a [production coordinator diagnostic](docs/guides/cla-review.md#verify-the-production-coordinator-while-suspended) for three protected GitHub jobs while external merges are suspended.

- Added a [GPUI Pods prototype](experiments/gpui-pods/README.md) for testing virtualized lists on desktop and in the browser with synthetic Kubernetes data. It runs separately from the supported application.

- Connected [custodian withdrawals](docs/guides/cla-review.md#decision-withdrawal) and the [three-job merge coordinator](docs/guides/cla-review.md#protected-three-job-handoff). External merging remains disabled pending live verification.

- Added a [protected production relay diagnostic](docs/guides/cla-review.md#test-the-production-relay) and a read-only check for the first contributor invitation. External merges remain suspended.

- Added an [isolated three-job withdrawal rehearsal](docs/guides/cla-review.md#rehearse-authenticated-withdrawal) with a scoped encrypted handoff, GitHub job authentication, durable replay protection and a stale authorization test. Production grants remain suspended.

- Staged [authentication and private message framing for the CLA reader and merge jobs](docs/guides/cla-review.md#authenticate-the-reader-and-merge-jobs). No production service or permission changes.

- Added [private CLA challenge delivery checks](docs/guides/cla-review.md#verify-private-challenge-delivery) and a two-process rehearsal. The reader retrieves the pending order independently. External merges remain suspended.

- Added a [protected diagnostic for GitHub job identities](docs/guides/cla-review.md#verify-live-github-job-identities) for the CLA reader and merge jobs. External merges stay suspended.

- Added [signed administrator and guest build evidence](docs/guides/cla-review.md#verify-administrator-and-guest-evidence) for the suspended external merge coordinator. Recorded the isolated R2 withdrawal and cleanup results.

- Separated [CLA challenge replies](docs/guides/cla-review.md#verify-the-reply-writer) from merge requests. The private reader checks the pending R2 challenge before and after signing.

- Staged the [external merge coordinator](docs/guides/cla-review.md#external-merge-coordinator) with signed integration checks and withdrawal tests. External merges remain suspended.

- Activated [App-only updates to main](docs/guides/cla-review.md#enforce-app-only-updates) and documented how to verify the first merge and recover from a failed deployment. All six checks remain mandatory.

- Added [protected CLA verification](docs/guides/cla-review.md#protected-approval-verification) with a suspended test, signed source checks and run-specific proof validation. The reader cannot authorize merges.

- Extended [protected App merges](docs/guides/cla-review.md#enforce-app-only-updates) to signed maintainer changes with a separate deployment approval and six mandatory checks. External merges stay on hold.

- Bind [private CLA approval verification](docs/guides/cla-review.md#verify-one-private-approval) to the current recovery cutoff and require independent merge readback. External merges remain blocked.

- Enlarged the wheel and terminal prompt in the Windows and macOS app icons by 14% to make them easier to see at small sizes.

- Check authorship before inviting contributors and [independently verify confirmations](docs/guides/cla-review.md#verify-a-new-contributor-confirmation) after protected intake. External merges stay on hold.

- Added a protected [merge handoff comparison](docs/guides/cla-review.md#verify-the-merge-handoff) without issuing any storage or GitHub App tokens.

- Scheduled [CLA collection](docs/cla-activation.md) for eligible new fork PRs from 19 December 2026 at 23:00 UTC. Confirm only when invited by the policy App. External merges remain blocked.

- Check copied runtime assets against both their file digests and the [locked source package](docs/open-source-policy.md#run-and-interpret-the-checks).

- Added [protected initialization](docs/guides/cla-review.md#initial-suspended-order) for a suspended CLA order with independent readback before activation.

- Exercise the decision withdrawal adapter in the [isolated CLA rehearsal](docs/guides/cla-review.md#private-storage-rehearsal) and verify that repeat requests preserve the original marker.

- Added a [protected maintainer merge pilot](docs/guides/cla-review.md#protected-maintainer-merges) with separate deployment approval and six required checks.

- Added [decision withdrawal checks](docs/guides/cla-review.md#decision-withdrawal) that preserve earlier merge authorizations and verify the withdrawal marker before confirmation.

- Verify [signed ruleset snapshots](docs/guides/cla-review.md#signed-ruleset-rehearsal) during read-only maintainer deployments without giving workflows administrator credentials.

- Added a [read-only maintainer preflight](docs/guides/cla-review.md#maintainer-merge-rehearsal) for signed changes and protected deployment approvals.

- Test temporary R2 access to one synthetic order object and denial on a second in the [isolated CLA rehearsal](docs/guides/cla-review.md#private-storage-rehearsal).

- Connect the CLA merge App adapter to [short-lived R2 access](docs/guides/cla-review.md#short-lived-merge-access) for one authorization object. Live dispatch and collection remain disabled.

- [YAML edits](docs/guides/yaml-editing.md#latest-yaml-edit-time) now set `kubecmdr.io/last-edited-at` to the Kubernetes API server time from the read just before Apply. A missing or invalid server date blocks the edit.

- Added [local YAML review](docs/guides/yaml-editing.md#local-review-only) for eligible namespaced resources such as KafkaConnector when the specific APIService lookup returns HTTP 403. Routing is unknown and **Apply without preview** sends a live change the server may reject or modify. Review again if the mode or local patch changes. Check the current object after an uncertain result.

- Fixed the extra space to the left of the logo in the Windows desktop app. The top bar now uses the standard 12 px inset.
- Skip the [shared native cache step](docs/guides/branch-protection.md#integration-build-cache) for integration branches on both platforms.

- Require [isolated guest results](docs/guides/review-operations.md#laptop-isolation) on maintainer integration branches. External merges stay blocked.

- Added a protected [merge App check](docs/guides/cla-review.md#verify-the-merge-app) and a single-use CLA merge adapter. Collection and external merges remain closed.

- Pinned [laptop checks](docs/guides/review-operations.md#controller-transition) to the reviewed controller merge. Maintainer and isolated guest builds require separate evidence.

- Added [CLA withdrawal checks](docs/guides/cla-review.md#production-withdrawal-boundary) around private coverage and comment invalidation. Integration rehearsals require matching isolated guest results. Collection and external merges remain closed.

- Added an offline [signed integration check](docs/guides/cla-review.md#signed-integration-rehearsal) for preserving contributor commits, independent approval and withdrawal ordering. External merges stay closed.

- Isolated [synthetic CLA rehearsals](docs/guides/cla-review.md#private-storage-rehearsal) in a separate private EU bucket with dedicated credentials.

- Distinguished GitHub Actions retention, Cloudflare R2 deletion and provider backups from Dadasco’s retention schedule in the [privacy notice](docs/contributor-privacy.md#retention-schedule). CLA collection remains closed.

- Added the [GPUI resource explorer](experiments/gpui-pods/README.md#connected-preview) for desktop and web.
  - Find GKE clusters by project or enter a location, cluster name and endpoint manually in GPUI. Review partial results and choose when to connect. Failed connections keep the submitted details for retry. Navigate long lists with the keyboard, including after scrolling with the mouse or pressing End and Enter in quick succession.
  - Set up Google Sign-In, use Application Default Credentials, review kubeconfig token sharing and confirm account removal in [Connections](experiments/gpui-pods/README.md#connections-screen). Hosted users can sign out.
  - Use the arrow keys and Space to select namespaces in the [GPUI explorer](experiments/gpui-pods/README.md#connected-preview). Escape returns to the namespace button, even with a search in progress.
  - Reuse GPUI log row positions when long Unicode streams roll past the 1 MiB retention limit.
  - Use the browser’s local fonts for supported Chinese, Japanese and Korean characters missing from the GPUI preview fonts.
  - Wrap wide characters by their console width in GPUI Pod logs and keep the active search result in view as the window changes size.
  - Close the active GPUI volume browser with Command-W on macOS and run the same session cleanup as the native close button.
  - Read the highlighted cluster, namespace and Google picker choices during GPUI browser keyboard navigation.
  - Open Restart, Scale and Delete directly from GPUI Deployment and StatefulSet rows when workload actions are enabled. Confirmation buttons announce the target and warnings.
  - Expose visible GPUI resource rows, sort direction, container descriptions and selection to browser screen readers.
  - Announce GPUI browser focus changes and selected resources through a single status region.
  - Test a standalone [hosted GPUI image](docs/guides/hosted.md#test-the-standalone-gpui-image) with the existing HTTPS and authorization fixtures.
  - Check active GPUI crate versions on macOS, Windows and WebAssembly against existing dependency approvals and distribution holds.
  - Package a local native GPUI preview with `npm run bundle:gpui` in a separate directory from release builds.
  - Build the GPUI desktop and browser previews from PowerShell or a Mac shell with `npm run build:gpui`.
  - Read GPUI shell history with Shift+Page Up and Shift+Page Down. Forward modified function and editing keys to terminal programs.
  - Report focus changes and pixel mouse positions to GPUI Pod shell programs that request them.
  - Explain the [automatic edit timestamp](docs/guides/yaml-editing.md#latest-yaml-edit-time) in both server and local GPUI YAML reviews. The editor keeps the draft and explains failures caused by an invalid server date or a changed timestamp.
  - Round the corners of GPUI YAML and file previews to match Logs and size the line-number gutter to fit the displayed numbers.
  - Select and copy passages from GPUI logs, YAML and file previews on desktop and web. Select All respects filters and file pages.
  - Match GPUI YAML, draft and review text and Pod and volume file previews to the dark 11 px monospace log console.
  - Restore the dark console and 11 px monospace type in GPUI Pod logs on desktop and web, including filtered and empty output.
  - Restore the kubecmdr, File, Edit, View, Window and Help menus in the GPUI macOS preview. Close and Quit keep the existing draft and pending write checks.
  - Double-click the empty part of the GPUI title bar on macOS to maximize or restore the window.
  - Scroll stacked GPUI port forward warnings to keep the focused dismiss button visible during keyboard navigation.
  - Keep GPUI resource and namespace pickers within short windows when alerts appear above the toolbar.
  - Align GPUI warning and confirmation banners so the table and dismiss button stay in place when the outcome changes.
  - Show [workload action results](experiments/gpui-pods/README.md#optional-workload-actions) above the GPUI table. Scale, restart and delete requests now close the dialog and refresh the list automatically.
  - Show [port forward failures](experiments/gpui-pods/README.md#optional-port-forwarding) above the GPUI workspace. Dismiss individual alerts without opening Port Forwards.
  - Show the kubecmdr icon in the Dock and Windows taskbar when running the [GPUI desktop preview](experiments/gpui-pods/README.md#connected-preview).
  - Reclaim the space beside the [GPUI logo](experiments/gpui-pods/README.md#connected-preview) in full screen and show an Exit Full Screen button.
  - Preserve the [other sidebar width](experiments/gpui-pods/README.md#panel-settings) when the window changes size mid-drag.
  - Launch the Windows [GPUI desktop preview](experiments/gpui-pods/README.md#connected-preview) without an extra console window in release builds.
  - Restore [local web panel settings](experiments/gpui-pods/README.md#panel-settings) across React and GPUI tabs. Narrow sidebar drags now save on release.
  - Match the [desktop explorer](experiments/gpui-pods/README.md#connected-preview) window limits and give macOS window controls space in the header.
  - Keep the cluster picker and hosted Sign out visible in the [GPUI header](experiments/gpui-pods/README.md#cluster-menu) on small screens.
  - Build all six optional GPUI workflows together with the [combined desktop and web build](experiments/gpui-pods/README.md#combined-development-build). Omit `--full` from `npm run build:gpui -- both --full` to test the read-only configuration.
  - Release the browser’s [volume window](experiments/gpui-pods/README.md#optional-volume-browser) channel and unused ticket when the child renderer fails to initialize.
  - Sign out from the [hosted GPUI explorer](experiments/gpui-pods/README.md#cluster-menu) without first returning to Connections.
  - Show mode-specific [session recovery instructions](experiments/gpui-pods/README.md#connections-screen) after sign-out or expiry without automatically opening a new tab session.
  - Start hosted sign-in from the [GPUI Connections screen](experiments/gpui-pods/README.md#connections-screen) with the Google panel open.
  - Return to GPUI after hosted Google sign-in when the user starts in the [GPUI browser explorer](experiments/gpui-pods/README.md#connected-preview).
  - Release the browser tab’s session when either renderer fails to start. Hosted sessions in other tabs stay open.
  - Use the [standalone browser build](experiments/gpui-pods/README.md#connected-preview) to run GPUI without building or embedding the React client.
  - Load one WebAssembly module in the [GPUI browser explorer](experiments/gpui-pods/README.md#connected-preview). The desktop and web builds now share the embedded Rust model.
  - Build the [GPUI desktop explorer](experiments/gpui-pods/README.md#connected-preview) with Cargo alone. About now includes the Lucide and Feather icon notices.
  - Open [About kubecmdr](experiments/gpui-pods/README.md#about-kubecmdr) from the GPUI header to check the application version, license and third-party notices without interrupting the current connection.
  - Expand folders in [Pod Files](experiments/gpui-pods/README.md#optional-pod-files) while keeping a file open. The GPUI preview now pages long files and highlights YAML on desktop and web.
  - [Browse persistent volumes and claims](experiments/gpui-pods/README.md#optional-volume-browser) in a separate GPUI window. The optional preview uses a temporary Job for read-only access. Local sessions can also recover eligible released volumes with explicit approval.
  - Reveal and copy one authorized [Secret key](experiments/gpui-pods/README.md#secret-details) in the GPUI preview. Values hide after 30 seconds or when the window loses focus.
  - Save, rename, remove and switch clusters from the [GPUI cluster menu](experiments/gpui-pods/README.md#cluster-menu). Removing a saved entry keeps the current connection open. Hosted saves last for the current tab.
  - Recover an expired OIDC session in the GPUI preview. Sign in through the browser, reload external credentials or retry saving without requesting another grant.
  - Start from a centered Connections screen with saved clusters, accounts and expandable providers. Open Kubeconfig to see the file, context and namespace before connecting.
  - Browse discovered resources, filter by namespace and watch changes. Large lists load in validated pages. The previous list stays visible during refresh. Compact rows and virtual scrolling reduce memory use for large inventories and catalogs. The preview skips timer-driven redraws while visible ages and usage stay unchanged.
  - Refine a name search without sorting the entire inventory again on each keystroke.
  - Keep your place in a scrolled resource table as watches add or remove rows above it. The Containers column shrinks when the widest Pod leaves the list.
  - Explore Kustomization and HelmRelease dependency graphs in GPUI. Search for individual Pods in groups and expand release inventories in place.
  - Trace FluxCD sources to managed resources across namespaces. Expand branches on demand, follow health and revisions, and inspect discovered resources from the tree.
  - Try [port forwarding](experiments/gpui-pods/README.md#optional-port-forwarding) in the GPUI preview on Mac or local web. Select a TCP port in Pods or Services and manage listeners across namespaces.
  - Browse [container files](experiments/gpui-pods/README.md#optional-pod-files) in a separately enabled GPUI preview. Review the connection-wide exec warning before listing directories, previewing text or calculating disk usage.
  - Open [Pod shells](experiments/gpui-pods/README.md#optional-pod-shells) in a resizable GPUI dock on desktop or local web. Shells require a separate build switch and Kubernetes exec access. Use the keyboard to switch or close tabs and resize the dock. When terminal programs request mouse input, hold Shift to select or scroll locally. Hosted web and standard previews keep shells disabled.
  - In builds with [workload actions](experiments/gpui-pods/README.md#optional-workload-actions), check permissions and confirm a Deployment or StatefulSet restart, replica change or deletion.
  - Try [YAML editing](experiments/gpui-pods/README.md#optional-yaml-editor) in a separately enabled desktop or browser build. Search unsaved YAML without moving the caret. Syntax colors and green line numbers help identify changes. When validation reports a location, the editor marks the line in red and moves the cursor to the error. A discard prompt keeps the draft visible and focuses **Keep editing**. Confirming a desktop window close now closes the window. Review field changes with readable paths and a separate section for changes from Kubernetes. Compare original, current and draft values to resolve conflicts. Local reviews show a warning and require **Apply without preview**. Standard GPUI builds remain read-only.
  - Switch CronJobs between List and Calendar. Inspect planned starts by local hour, including clock changes, frequent jobs and warnings for unknown schedules.
  - Inspect Pod conditions and configuration, jump to scheduling events or failing containers and check dual-stack addresses, port bindings, volume mounts, devices and placement rules. Explore labels, annotations and read-only YAML. Secret summaries list key names only.
  - Browse large event lists with the keyboard. GPUI renders nearby rows as you scroll, shows the newest Pod events first and preserves the server order for other resources.
  - Search YAML and current or previous container logs with Find and Filter. Copy the full manifest or matching log lines. The YAML tab confirms copying and selects the document for keyboard copying if the browser blocks clipboard access. The log viewer remembers the wrapping preference.
  - Inspect individual readings on GPUI Pod Metrics and Cluster Info charts. Both ends of the time range are labeled and gaps in the data interrupt the line and shading.
  - Check readiness, capacity and workload counts in Cluster Info. Inspect resource usage for nodes, Pods, controllers, autoscalers, configuration and network resources. Network → Routes groups matches by hostname and shows destinations, listener evidence and usage. Cluster Info and Pod Metrics include interactive live charts and one-hour Cloud Monitoring charts for Google connections.
  - GPUI performance checks now flag incomplete recordings and can verify visible updates from 1,000 through 100,000 Pods.
  - The synthetic GPUI preview uses loopback port 4173 so WebKit can open it.
- Single-namespace lists and watches now discard resources returned outside the selected namespace.

- Clarified when a withdrawal blocks a merge in the [CLA](CLA.md) and [privacy notice](docs/contributor-privacy.md). The [activation record](docs/cla-activation.md) keeps collection closed.

- Require both [native platform checks](docs/guides/branch-protection.md#native-parity-checks) alongside the four App checks. The policy App rejects skipped tests and mismatched workflow evidence.

- Added a [read-only check for lost merge responses](docs/guides/cla-review.md#verified-lab-result-and-lost-responses) and recorded the synthetic withdrawal test. External merges remain closed.

- Added an optional [R2 withdrawal and GitHub merge rehearsal](docs/guides/cla-review.md#optional-lab-handoff) limited to a single synthetic PR. Production access is unchanged.

- Documented the [isolated merge rehearsal](docs/guides/cla-review.md#isolated-merge-authority-rehearsal) and added an offline check for unexpected exceptions to the proposed merge rules. Live branch protection is unchanged.

- Added [CLA authorization and withdrawal ordering tests](docs/guides/cla-review.md#ordering-withdrawals-and-final-authorization) and separated pauses in new confirmations from withdrawal handling. Collection and external merges remain closed.

- Bound CLA proofs to the recovery cutoff and approval update time. The policy App now attempts to revoke both PR heads when a push overlaps a successful check write. External merges remain closed.

- Added a [protected recovery check](docs/guides/cla-review.md#verify-recovery-while-suspended) for the custodian verification key and the independent cutoff while CLA issuance is suspended.

- Added [offline custodian signing and recovery checks](docs/guides/cla-review.md#local-signing-and-recovery). The merge rehearsal now repeats coverage checks at commit to catch missed withdrawals. Collection and external merges remain closed.

- Updated CLA storage reads to use structured AWS CLI errors so retry counts cannot obscure missing objects. Documented how to retain protected test secrets between approved runs.

- Extended the [private storage rehearsal](docs/guides/cla-review.md#manual-synthetic-storage-test) to withdraw a decision during download and verify object identity before cleanup.

- Replaced per-PR approval files in the offline CLA reader with a single custodian verification key. Added [decision deletion and merge withdrawal tests](docs/guides/cla-review.md#decision-retention-and-merge-withdrawal). Collection and external merges remain closed.

- Added a protected [read-only check for the suspended CLA approval window](docs/guides/cla-review.md#verify-the-suspended-approval-window).
- Verified [approval withdrawal and expiry in the GitHub rehearsal](docs/guides/cla-review.md#live-withdrawal-rehearsal) and added tests for a failed final lookup.
- Report the failed stage and cleanup status of [synthetic CLA storage tests](docs/guides/cla-review.md) without disclosing private records.

- Rehearsed [GitHub approval expiry and withdrawal](docs/guides/cla-review.md#proposed-github-approval-window) during CLA rechecks. Live collection stays closed.
- Verify [CLA withdrawal markers](docs/guides/cla-review.md) after writes and isolate concurrent R2 operations. Collection remains closed.

- Prepared a manual [private approval access check](docs/guides/cla-review.md#verify-private-approval-access) without opening CLA collection.
- Added a read-only [CLA custodian decision check](docs/guides/cla-review.md#private-custodian-decisions) with [independent GitHub approval verification](docs/guides/cla-review.md#independent-github-approval-lookup). Collection stays closed.

- Prepared a [private CLA reader and signing check](docs/guides/cla-review.md#verify-the-protected-signing-key). Collection and external merges remain closed.

- Added a read-only [six-check preview and verification plan](docs/guides/branch-protection.md#native-parity-checks) for native Windows and macOS tests. Live protections are unchanged.

- Confirmed [international transfer safeguards](docs/contributor-privacy.md#where-your-information-will-be-processed) for contributor records. Collection remains closed.
- Added an offline [PR history check](docs/guides/cla-review.md#verify-the-original-submission) for CLA confirmations on closed and reopened submissions. Collection remains closed.
- Native CI tests now reuse [dependency downloads and Rust compiler outputs](CONTRIBUTING.md#native-test-caches). Windows and macOS release checks run overlapping suites together.
- Added a read-only [recovery check](docs/guides/cla-review.md) for interrupted CLA record removals.

- Added an offline [CLA recheck](docs/guides/cla-review.md#recheck-after-a-successful-check) for stale approvals, withdrawals and failed invalidation after a successful policy check.
- Added a protected [CLA credential check](docs/guides/cla-review.md#verify-credential-separation) and offline verification of individual and company grants. Collection and external merges remain closed.
- Added an offline [CLA participant check](docs/guides/cla-review.md#private-coverage-issuer) for missing authors, co-authors and company decisions. Collection stays closed.

## [0.3.3] - 2026-12-18

- Fixed the Windows release workflow so the signing job can receive its protected Google Desktop client. The v0.3.2 tag produced no Windows downloads. This release carries forward Windows x64 OIDC kubeconfig support and built-in Google sign-in from that revision.
- Local OIDC public-key validation uses rsa 0.10.0. Token verification still includes rsa 0.9.10 through openidconnect. See the [dependency review](docs/guides/oidc-runtime-review.md#direct-rsa-transition). macOS distribution remains on hold.

## [0.3.2] - 2026-12-17

- Windows x64 now supports [OIDC kubeconfigs](docs/guides/oidc.md) in the desktop app and local web server. Sign in through the browser and renew sessions using private storage. Sharing future refreshes with other tools is optional.
- The signed Windows installer and portable app include a Google sign-in client. Choose **Sign in with Google** without importing a client file. See [help for older builds](docs/guides/google.md#no-built-in-client-in-this-build).
- Updated [local OIDC public key validation](docs/guides/oidc-runtime-review.md#direct-rsa-transition) to rsa 0.10.0. Token verification still depends on rsa 0.9.10 through openidconnect.
- The Mac About window now opens at 800 × 700 and keeps the license formatting readable. macOS downloads remain on hold.
- Published the [CLA](CLA.md) and [contributor privacy notice](docs/contributor-privacy.md). Added [verification and retention safeguards](docs/guides/cla-review.md). Collection and external merges remain closed.

## [0.3.1] - 2026-12-17

- Fixed extraction of Windows build tools under Git Bash. Windows packaging now verifies that both the portable and installed apps open a window before distribution. The v0.3.0 build stopped before signing.

- Prepared Windows x64 installer and portable ZIP distribution with [publisher verification](docs/guides/windows.md#verify-a-signed-release), third-party notices and [layout worker source instructions](docs/open-source-policy.md#fluxcd-graph-intake). macOS packaging remains disabled.

- Maintainers can [check Windows signing settings](docs/guides/windows.md#check-signing-while-releases-are-locked) with release tags locked. The validator checks the required reviewer, administrator bypass and absence of stored signing secrets.

- Expanded the [draft contributor agreement](CLA.md) and added [offline checks](docs/guides/cla-review.md) for individual and organization-owned contributions. Assent remains disabled and external merges remain on hold.

- Clarified [which pod references count](README.md#check-configmap-and-secret-usage) toward ConfigMap and Secret usage and how to investigate missing readings.

- Fixed the [Mac review requester](docs/guides/review-operations.md#operate-the-mac-requester) skipping a newly authorized revision when Codex updated an earlier summary in place. The guide now covers [updating the pinned copy](docs/guides/review-operations.md#update-the-pinned-mac-copy) and [review after a branch update](docs/guides/review-refresh.md#review-after-a-branch-update).

- The [review policy workflow](docs/guides/review-refresh.md#identify-the-failed-stage) now reports which verification stage failed without exposing raw errors. Maintainers can tell when earlier approvals may still be visible.

- The [publication validator](docs/guides/branch-protection.md#check-the-live-settings) can verify the temporary pause on hosted external macOS builds with `--source-only --laptop-only`. The standard check still requires those builds to be enabled.

- [Native Codex](docs/guides/review-operations.md) is now the only PR reviewer accepted by the policy App. The direct Responses API and API-backed Codex Action are retired. All four checks remain required.

- Maintainers can [request a native Codex receipt](docs/guides/review-operations.md#operate-the-mac-requester) once per signed revision after laptop checks pass.

- On macOS, the desktop app and local web server now open [OIDC kubeconfigs](docs/guides/oidc.md) and automatically renew ID tokens when a refresh token is available. Refreshed credentials stay in Keychain by default. You can opt in to sharing them with kubectl for eligible files under `~/.kube/`.

- The [release verifier](docs/releasing.md) now checks native Codex receipts for merged PRs, including those whose branches were deleted after merge. All four policy App checks remain mandatory.

- The [code review rules](AGENTS.md#code-review-rules) cover cluster context, credentials and review automation. The policy App can [verify native Codex reviews](docs/guides/review-operations.md#native-review-verification) for explicitly selected commits. A separate security review with findings or incomplete results blocks approval. The App checks the full commit ID against the PR timeline and rejects stale or ambiguous receipts. A clean summary alone cannot clear the check.

- The policy App verifies [private laptop checks](docs/guides/review-operations.md#laptop-check-migration) for each PR revision. Quality and Dependencies run on the Mac, with external code isolated in a disposable VM and hosted external Mac builds paused.

- [YAML search](docs/guides/yaml-editing.md) now protects the draft’s undo history even when you type as soon as the editor opens.

- [FluxCD graphs](docs/guides/fluxcd.md) group sibling Pods and scaled-down ReplicaSets. Expand a HelmRelease inside its Kustomization or open its graph from the FluxCD tree.

- The dependency scanner now requires the [approved runtime graph](docs/guides/oidc-runtime-review.md) on all five targets. The temporary Mac OIDC exception has been removed. Mac distribution remains blocked.

- [Contributors](CONTRIBUTING.md#submit-and-review) can check what each signed review authorization covers. Workflow tests verify the review job separately from the other Actions checks.

- The [security policy](SECURITY.md) explains how to report a vulnerability privately through GitHub and what to do if the form is unavailable.

- The [source-only publication procedure](docs/guides/publication.md) keeps release tags locked and defers production review keys until main protection is verified. Maintainers can [check release evidence](docs/releasing.md) before tagging. Versioned builds verify the signed tag before packaging.

- [Native reviews verified in GitHub Actions](docs/guides/review-operations.md) require signed consent for each head. The sole maintainer can merge their own signed PR after the review App and three CI checks pass. External contributions remain blocked. During a [shared refresh](docs/guides/review-refresh.md), a PR with a merge conflict stays blocked while other PRs continue through review.

- Maintainers can [check source publication](docs/guides/branch-protection.md#check-the-live-settings) without Windows signing setup. The policy service rejects approval when its App ID matches the GitHub Actions issuer.

- [Windows previews](docs/guides/windows.md#maintainer-builds) now run separately from release signing, without deployment environment access or permission to request a cloud identity token. Preview builds are separate from signed releases.

- Maintainers can follow the [controlled source-only cutover](docs/guides/publication.md#controlled-source-only-cutover) when GitHub requires public visibility for specific controls. The procedure separates approval to change visibility from approval to resume work.

- The new wheel and terminal icon identifies kubecmdr on Mac, Windows and the web. Charcoal navigation and peach selections make the active resource easier to spot. Request markers and completed-container checks are purple. The [CronJob calendar](docs/guides/cronjob-calendar.md#compare-hours) uses peach through copper for individual starts.
- Mac packaging checks distribution eligibility before requesting access to the [release environment](docs/releasing.md#collect-release-evidence). Maintainers must configure the Desktop OAuth client there before building a DMG.
- Maintainers can [check release settings](docs/guides/branch-protection.md#check-the-live-settings) and generate the Windows signing identity from GitHub without changing repository settings.

## [0.3.0] - 2026-12-14

### Search and troubleshoot

- Open the [FluxCD Kustomization graph](docs/guides/fluxcd.md#explore-a-kustomization-graph) to trace ownership and external dependencies. Filter by health to find a failing Pod, then open its logs directly from the graph.
- Open a [Pod shell](README.md#pod-shells) from **Containers** in the Mac or Windows app or a local browser. Each running container can have its own terminal tab. Sessions stay open as you switch namespaces. Hosted sessions do not offer shell access.
- Press **Cmd+F** or **Ctrl+F** to [search YAML and Pod logs](README.md#search-yaml-and-pod-logs), including unsaved YAML edits. Filter live logs for `timeout`, then switch to **Find** to read the surrounding lines without losing your search.
- Turn off [**Wrap lines**](README.md#read-long-log-lines) to scroll across long log entries while **Follow** stays on. kubecmdr remembers your choice.
- [Forward a TCP port](README.md#forward-a-tcp-port) from a Pod or Service to `127.0.0.1` in the Mac app or local browser. Copy addresses and stop connections under **Network → Port Forwards**. Switching clusters or disconnecting stops active forwards.

### Manage workloads and storage

- Use the [Actions menu](README.md#deployment-and-statefulset-actions) to scale or delete Deployments. StatefulSets now support restart, scale and delete. Each action checks your permissions. Deletion requires the exact workload name. Review the StatefulSet’s claim retention policy before scaling down or deleting it.
- Use [**Browse Files**](README.md#browse-persistent-volumes) on a filesystem volume or claim to inspect files through a temporary Job with a read-only mount. [Hosted sessions](docs/guides/hosted.md#volume-browser) support bound volumes only and require the operator to allowlist the cluster and namespace.
- On desktop and local web, [browse released volumes](README.md#browse-a-released-volume) with the `Retain` policy. If the original namespace is gone, choose a trusted replacement. Confirming the temporary binding permanently replaces the old claim reference.

### Navigate and compare resources

- [Find a resource type](README.md#find-a-resource-type) from the toolbar with the sidebar hidden. kubecmdr restores sidebar visibility, separate widths for desktop and narrow screens, and the details panel height across restarts.
- [Sort by CPU or memory](README.md#compare-cpu-and-memory) across nodes, workloads, namespaces and networking resources. PodDisruptionBudgets show the total usage of the running Pods each budget selects. Status badges distinguish scheduled and suspended CronJobs.
- Sort [HorizontalPodAutoscalers and VerticalPodAutoscalers](README.md#configuration) by the live CPU or memory usage of their target workloads. Compare those totals with scaling targets and recommendations.
- [ResourceQuotas and LimitRanges](README.md#configuration) show namespace-wide CPU and memory usage. Rows in the same namespace repeat the totals. These tables and Namespaces exclude Pending Pods even if a container has started.
- Sort [ConfigMaps and Secrets](README.md#configuration) by the CPU or memory usage of running Pods that reference them. Each Pod counts once per row, even if it references the same object several times. Secret values stay masked.
- [Local timestamps](README.md#read-local-timestamps) include seconds and a time zone. Raw YAML, JSON and log text keep their original timestamps.
- New guides explain how to [trace HTTP and gRPC routes](docs/guides/routes.md) and [check CronJob starts across a maintenance window](docs/guides/cronjob-calendar.md#which-starts-affect-the-color).

### Builds and distribution

- **macOS distribution remains on hold** pending review of [ten Apple dependencies](docs/open-source-policy.md#cargo-inventory-restrictions). Windows and hosted builds have separate checks. [Windows release builds](docs/guides/windows.md#verify-a-signed-release) require trusted signatures.
- The [dependency checks](docs/open-source-policy.md#run-and-interpret-the-checks) verify package versions, checksums, license notices and required source archives. They enforce development-only restrictions and verify that the hosted image excludes `media-types`.
- The [FluxCD graph dependency review](docs/open-source-policy.md#fluxcd-graph-intake) covers 21 pinned packages. The layout worker requires verified sources, an EPL-2.0 notice and source availability instructions before distribution.
- [Pull requests](CONTRIBUTING.md#prepare-a-workstation) run static checks and unit tests. The dependency report lists changed files and explains why the hosted scan ran or was skipped. Daily and versioned scans still run in full.
- [**Prepare next release**](docs/releasing.md#prepare-a-version-pr) proposes version changes and dated notes on a fresh branch for review. Versioned builds run integration and platform tests before packaging.

## [0.2.0] - 2026-12-13

- Published the [Apple Silicon DMG](https://github.com/dadasco/kubecmdr/releases/tag/v0.2.0). The [Windows downloads](docs/guides/windows.md) were rebuilt from a later commit with a preview certificate.
- Search Routes by host, path or backend and compare Service addresses and ports.
- Read the latest resource condition and restart a Deployment after a permission check and confirmation.
- Sign in to Google with the Desktop OAuth client bundled in new Mac installers. Custom clients remain available under Advanced.
- Browse Pod files with explicit consent and review YAML patches before applying them to existing resources.
- Plan maintenance with the weekly CronJob calendar. Trace FluxCD health from sources to Pods and find events in a single view.
- Inspect workload health, node allocation, container status, live usage and previous Pod logs. Compare configuration resources and reveal individual Secret values temporarily.

## [0.1.0] - 2026-12-12

- Published the [Apple Silicon DMG and SHA-256 checksum](https://github.com/dadasco/kubecmdr/releases/tag/v0.1.0). See the [original acceptance record](docs/guides/acceptance.md) for verified features and outstanding live checks.
