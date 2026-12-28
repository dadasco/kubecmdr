# GPUI verification and Pods benchmarks

See the [GPUI acceptance record](../../../docs/guides/acceptance.md#gpui-verification-on-27-december-2026) for the merged desktop, browser and packaging checks. The original measurements below date from 19 December 2026 on an M5 Pro. They compare the synthetic GPUI preview with the former React client. GPUI now runs on desktop and in the browser. The historical timings do not establish feature parity or release readiness.

## Desktop window check

From the repository root after `npm ci`, run the [native UI example](desktop/window.rs) on an interactive macOS or Windows desktop.

```sh
cargo run --locked --manifest-path experiments/gpui-pods/Cargo.toml --all-features --example desktop_ui
```

The check uses a fresh temporary home and a synthetic kubeconfig. It sends key events directly to GPUI. It checks Tab focus, Enter to open About, navigation keys, Escape to close only About, reverse Tab and a narrow resize. It never requests a connection. Use a private user temp directory on Windows.

For visual comparison set `GPUI_UI_OUTPUT` to an empty absolute directory before running. The check captures only its own windows by process ID and title. macOS needs permission to capture those windows. Windows uses PowerShell 7 and PrintWindow. Compare Connections at 940 × 670 and 400 × 620 logical pixels and About at 800 × 700. Account for native window borders, scale and font metrics. Check the header, provider cards, notices, focus and footer for clipping, missing icons or overlap. An absent, blank or incomplete image gives no visual evidence. Screen readers, system shortcuts, IME and real credentials require separate checks.

### Desktop comparison on 24 December 2026

The [native window run](https://github.com/dadasco/kubecmdr/actions/runs/51537720102) used the desktop sources at `00abb97`. The two platforms opened Connections, moved focus to About, opened it with Enter, handled End, Home, Page Down, Page Up and Tab, and closed only About with Escape. Reverse Tab highlighted the license footer after resizing.

The three pairs of captures showed the same provider order, icons, edit availability, version and notices. The provider cards aligned horizontally at 940 and 400 pixels wide. Text rasterization and line lengths varied with the system fonts. The Mac capture included its title bar and the display limited the taller windows. The About text continued below the visible scroll area on both platforms. No controls overlapped in these views.

This comparison covers GPUI event dispatch in real windows, with synthetic data. It does not exercise OS input routing, actual sign-in, a live cluster or screen-reader output. The temporary capture workflow was removed after verification so the final PR has the six expected checks. The example above remains available for repeat runs.

## Search and scroll check at e4cc764

The [six Chrome runs](measurements-e4cc764-chrome.jsonl) cover the synthetic preview. Each rendered 26 rows initially, scrolled to row 180 and applied 120 scheduled updates. The last update changed a visible row at every size. No dispatch backlog was recorded. Values for 10,000 Pods are three-run medians. Other sizes have a single trial.

| Pods | First list after fixture setup | Search | Clear | Peak sampled Chrome RSS |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 140.4 ms | 20.9 ms | 31.5 ms | 841 MiB |
| 10,000 | 168.6 ms | 30.2 ms | 34.7 ms | 901 MiB |
| 50,000 | 346.3 ms | 27.2 ms | 33.2 ms | 1,152 MiB |
| 100,000 | 782.7 ms | 26.8 ms | 33.0 ms | 1,464 MiB |

Chrome RSS covers the whole synthetic client, including generated fixtures. The [connected allocation probe](../README.md#verify-connected-behavior) measures only Rust allocations. The synthetic search enters one complete query. The separate Rust typing probe checks progressively narrower searches. Clearing or broadening a search still scans and sorts the inventory.

The macOS search and scroll run at `e4cc764` was incomplete. An earlier build with the live feature left the synthetic executable disabled. After rebuilding the synthetic executable, the 10,000-Pod window timed out at 90 seconds while the display was locked. The two-platform check correctly rejected this capture. The native figures below are historical.

To check the Chrome evidence, run these commands from the preview directory.

```sh
node --test tests/benchmark.test.mjs
node tests/benchmark.mjs tests/measurements-e4cc764-chrome.jsonl --matrix Chrome
```

For a new two-platform capture on macOS, keep the desktop unlocked, serve the synthetic build on port 4173 and use the same absolute CARGO_TARGET_DIR in both terminals. Rebuild the synthetic binary after any live-feature tests. A recorder failure leaves the error in the output and exits with a nonzero status.

```sh
set -e
cargo build --release --locked --bin gpui-pods
out="$CARGO_TARGET_DIR/preview-trials.jsonl"
node tests/record.mjs Chrome gpui 1000 10000 10000 10000 50000 100000 > "$out"
node tests/record.mjs macOS gpui 1000 10000 10000 10000 50000 100000 >> "$out"
node tests/benchmark.mjs "$out" --matrix
```

The matrix check requires every size and three 10,000-Pod trials per platform. It checks row counts, visible updates and the 10,000-Pod timing thresholds. Omit the platform argument for both platforms. Keep single-platform results separate.

## Revised 10k check with an on-screen update

The independent review found that the original schedule missed rows 180–205 at 10k and above. Those rows were on screen after scrolling. The runs in the next section measure offscreen update throughput at those sizes. They cannot establish how long it takes to display a changed status.

The revised workload replaces the last upsert with a change to api-000181 from Running to ContainerCreating. GPUI checks the projected row in its rendered range. React checks the DOM text and the row's position in the viewport. The recorded `visibleChange` flag identifies successful revised runs. The test verifies the last rendered state and allows two animation callbacks after dispatch. It does not instrument physical display presentation.

| Revised 10k trial | First list | Search | Clear | 120 updates | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| GPUI macOS, three-run median | 96 ms | 17 ms | 21 ms | 11.925 s | 243 MiB |
| GPUI Chrome, three-run median | 190 ms | 21 ms | 33 ms | 11.950 s | 901 MiB |
| React macOS, single completed retry | 2,304 ms | 1,771 ms | 2,388 ms | 58.100 s | 1,242 MiB |
| React Chrome, single run | 1,381 ms | 464 ms | 1,413 ms | 47.131 s | 4,135 MiB |

Both GPUI clients passed the revised timing check. The first revised native React run timed out at 90 seconds after reporting 100 changes. Its isolated retry completed. Native memory figures omit WebKit helpers. Additional trials on an idle machine are needed. Do not compare the raw `maxFrameMs` field directly. GPUI sometimes samples every second animation callback while the React harness samples every callback.

## Hosted native interaction checks

The [25 December 2026 run](https://github.com/dadasco/kubecmdr/actions/runs/51801470815) at `d7619d4` used release builds of the synthetic executable. Both runners passed 14 Rust tests and three independent 10,000-Pod window replays. All six restored the full list after filtering, scrolled to offset 180 and rendered the change to Pod 181 after 120 updates. The windows had different available heights. Windows rendered 23 rows and macOS rendered 21.

| Hosted system | First list | Search | Clear | 120 updates |
| --- | ---: | ---: | ---: | ---: |
| [Windows Server 2022](https://github.com/dadasco/kubecmdr/actions/runs/51801470815/job/160145453305) | 142 ms | 42 ms | 47 ms | 11.959 s |
| [macOS 15](https://github.com/dadasco/kubecmdr/actions/runs/51801470815/job/160145453568) | 152 ms | 33 ms | 219 ms | 11.949 s |

These are three-run medians. Hosted macOS clear times of 216, 219 and 237 ms exceeded the 100 ms [reference M5 Pro target](../../../docs/superpowers/specs/2026-12-19-gpui-pods-explorer-design.md). The hosted check verifies interaction correctness on both systems. It does not establish a performance pass for the hosted Mac. The benchmark file retains the original reference measurements for macOS and Chrome and adds the first three Windows runs. Keep results from different machines separate when calculating medians. This replay measures neither native memory nor OS input handling.

## Original workload

[Raw trials](measurements.jsonl) include failures. The original table shows medians of three completed 10,000-Pod trials per interface. Times are milliseconds. Memory is sampled resident MiB. The native columns omit WebKit helpers and cannot establish a desktop memory saving.

| Measurement | GPUI macOS | React macOS | GPUI Chrome | React Chrome |
| --- | ---: | ---: | ---: | ---: |
| Launch or navigation to list | 407 | 2,664 | 276 | 1,572 |
| First list after fixture construction | 101 | 2,249 | 166 | 1,440 |
| Search | 17 | 1,650 | 24 | 445 |
| Clear | 17 | 2,309 | 33 | 1,269 |
| Scroll 180 rows | 508 | 6,766 | 1,000 | 1,065 |
| 120 updates | 11,925 | 60,248 | 11,949 | 46,115 |
| Largest schedule backlog in updates | 0 | 96 | 0 | 86 |
| Rows in the initial view tree | 26 | 10,000 | 26 | 10,000 |
| Peak sampled RSS | 242 | 1,231 | 897 | 4,347 |
| Final sampled RSS | 241 | 1,226 | 897 | 4,068 |

Both GPUI targets passed the proposed 10k latency thresholds. Browser CPU time across active processes at the end was about 4.9 seconds for GPUI and 68.7 seconds for React. Transfer is a tradeoff. GPUI fetched about 18.5 MB uncompressed. The React fixture shell fetched about 12.3 MB including a 10.6 MB JSON fixture. GPUI generates the same objects internally. Neither number predicts a packaged release.

GPUI completed 1k, 50k and 100k on both platforms. At 100k, first list took 438 ms on desktop and 561 ms in Chrome. Peak RSS reached 1,163 and 1,513 MiB respectively. Chrome search and keyboard selection opened the final Pod. The larger React browser runs triggered the 5 GiB renderer stop. One React browser trial loaded during a fixture rebuild and failed JSON parsing. Its replacement completed. The native React reference ran at 1k and 10k only. Larger native React tests need a reliable WebKit process budget first. The separate 10k Rust churn check applied 120 frames with a full comparison after each change in 168 ms. Its slowest step, including a relist, took 85 ms. This measures the model only.

## Method and limits

- Release builds, 1200 × 800, fixed synthetic clock, 50 namespaces, one to three app containers, initial usage, ascending name, inspector closed. The Rust exporter supplies the real React App and model with the same initial objects and 120 upserts. Search for `000007`, clear, scroll three rows per frame for 60 frames, then schedule an upsert every 100 ms. Backlog measures overdue events at dispatch. The final time includes two animation callbacks after the last update. Neither harness measures physical display time or verifies every intermediate pixel.
- GPUI materializes Rust values. React loads exported JSON before timing the first list. React receives initial samples while GPUI derives samples on row updates. The React fixture host uses a smaller discovery tree. These compare whole prototypes, including virtualization and data handling. They do not isolate toolkit overhead. Trials overlapped other local work. Re-run sequentially on an idle system for adoption decisions.
- Chrome 159 was started with a fresh profile for each trial. Cold time begins at navigation or native process spawn. RSS is sampled every 300 ms with ps, summed across Chrome's reported processes, with possible shared-page double counting. Native RSS covers only the launched application. End samples approximate steady usage. Native CPU, helper attribution, retained growth after repeated switches and full input-to-paint measurements remain outstanding. A case stops at 90 seconds or when a sampled renderer exceeds 5 GiB.
- Original timings preceded a selection lookup optimization and namespace keyboard fix. The revised 10k runs include both. Repeat before relying on thresholds for a merge.

## Reproduce

Follow the [synthetic build instructions](../README.md#synthetic-pods-preview) and [Playwright setup](../README.md#verify-synthetic-behavior). Serve the synthetic web build on port 4173. From the preview directory on an unlocked Mac, use the same absolute `CARGO_TARGET_DIR` as the build and capture fresh GPUI measurements.

```sh
trials=$(mktemp "$CARGO_TARGET_DIR/gpui-trials.XXXXXX")
node tests/record.mjs Chrome gpui 10000 10000 10000 1000 50000 100000 > "$trials"
node tests/record.mjs macOS gpui 10000 10000 10000 1000 50000 100000 >> "$trials"
node tests/benchmark.mjs "$trials" --matrix
cargo test --release --locked --test inventory -- --nocapture
```

The matrix checks all four sizes on both platforms, including three 10,000-Pod trials per platform. Use `node tests/benchmark.mjs` to check the saved historical measurements separately.

For native interaction evidence, keep the desktop unlocked. After `npm ci` at the repository root, run these commands from the GPUI directory on Windows and macOS with the same source revision.

```sh
cargo build --locked --release --bin gpui-pods
cargo test --locked --release
node --test tests/native-replay.test.mjs
node tests/native-replay.mjs
```

The [native parity jobs](../../../.github/workflows/parity.yml) run these checks through [the shared test script](../../../scripts/parity.mjs) on both Windows and macOS. Each job tests the synthetic benchmark before the connected GPUI client and host suites. The private store pass skips the replay to avoid running it twice. Each launch opens the real window with 10,000 synthetic Pods. GPUI frame callbacks filter to one result, clear the filter, scroll to offset 180 and apply 120 updates. Success requires the last status change to appear in the rendered rows. This exercises the application through its controls and view model. It does not simulate OS keyboard or mouse events.

Combine the three JSON output lines from each native system with the Chrome trials. Save the combined data to a new file and pass it to `node tests/benchmark.mjs FILE`. The assertions require three revised GPUI trials with the final change visible on each platform, bound the rendered row count and verify scroll position for both desktops. The same median timing thresholds apply to Windows, macOS and Chrome. The original measurements remain in the file to preserve the comparison.

## Workflow evidence and outstanding checks

- Run `node tests/connected.mjs --namespaces` to check the namespace dialog with 40 pages of synthetic names. Verify that Space reveals a scrolled-away choice before toggling it and that Escape restores the trigger even after typing. Check that selecting **All namespaces** twice starts only one new watch.
- Chrome passed search, sort, scroll, copy and cut against a test clipboard, manual multiple namespace entry after denied discovery, selection by UID, 390 px overlay, tab switching, expand and restore, snapshot retry, replacement, cluster changes, denied watch, load error, expiry and empty data. Screenshots cover 1200 × 800, 1440 × 900, widths 910 and 911, and 390 × 844. The original React reference was captured at 1200 × 800. GPUI uses Inter Regular in the browser. Weight, spacing, navigation contents, abbreviated inspector fields and small viewport behavior still differ. The canvas exposed only a textbox to the Chrome accessibility snapshot. Screen-reader parity is blocked.
- macOS ran the native window and benchmark. Manual desktop appearance, IME, clipboard, keyboard-only traversal, zoom, touch, high contrast and screen readers still need verification. The 10,000-Pod native replay covers Windows and macOS. Playwright Firefox 162.0.1 and WebKit 27.2 passed the synthetic browser suite, including selection of the last Pod in the 100,000-row list. The launcher now isolates Firefox support files and uses port 4173 for the synthetic preview. Chrome 159, Firefox 162.0.1 and WebKit 27.2 also passed the connected suite and the selector and routing checks on macOS using synthetic profiles. Safari itself remains untested. Browser timing and memory comparisons above cover Chrome only.
- The synthetic executable uses simplified responses for events, logs, GKE history, container details, resource discovery and permission states. Its timings describe only that executable.

## Connected preview coverage

Run `node scripts/parity.mjs` from the repository root after [preparing the workstation](../../../CONTRIBUTING.md#windows-and-macos-parity). Both native PR jobs run the locked desktop adapter tests with only `live` and then the full GPUI suite with all six options. Require explicit passes for profile isolation, account management, recovery, resource operations, terminal echo, forwarding and volume cleanup. An ignored or missing adapter scenario fails the job. The synthetic checks do not establish native appearance, assistive technology or real-cluster behavior.

The [connected explorer](../README.md#connected-preview) uses a shared Rust view on desktop and in WebAssembly. The browser still uses TypeScript for host access. The following checks use generated data, isolated profiles and local services.

| Workflow | Evidence | Limits |
| --- | --- | --- |
| About | [Build metadata and license tests](../src/about.rs) and [browser checks](../README.md#about-kubecmdr) cover the release version, notices, keyboard navigation, retained Pod selection and delayed cluster saves. | The [desktop comparison](#desktop-comparison-on-24-december-2026) covers keyboard opening and closing on macOS and Windows. A separate macOS smoke check verified reuse and cleanup with an isolated parent window. Native assistive technology remains unverified. |
| Connections | [Selection tests](connections.rs) cover same-named contexts, saved endpoints and provider filtering. The [browser checks](../README.md#connections-screen) exercise saved, empty and hosted profiles, retries and narrow screens. Hosted checks include opening Google Sign-In, rejecting an invalid destination and signing out from a connected cluster. | Credential checks use simulated sign-in, ADC and hosted sessions. Desktop tests use temporary files. Real OAuth, native file dialogs and OS credential storage still need manual verification. |
| Cluster menu | [Selection tests](connections.rs) check full selections, validation and host replies. The [browser suite](connected.mjs) covers saving, retargeting, removal, switching, interrupted sign-in and tab-only saves. The [desktop adapter](../src/live/native.rs) saves, retargets and removes a profile using a temporary kubeconfig on both LF and CRLF checkouts. | Synthetic profiles only. Interactive Windows and real cluster behavior still need verification. |
| OIDC recovery | [Selection and status checks](connections.rs) cover same-named contexts, revocation and retries. The [browser suite](connected.mjs) exercises cancellation during start and polling, save failures, warnings and reconnection. The [native adapter test](../src/live/native.rs) rejects a stale binding before launch. | Browser replies are simulated. Real issuer sign-in and OS credential storage require separate verification. |
| Resource lists | [Inventory tests](inventory.rs) cover sorted and filtered watches and identity through relists. The connected browser suite checks paging, session changes and cancellation. The `--anchor` scenario compares row positions before and after updates in Chrome, Firefox and WebKit. | Scrolling support covers the main table. Combined Routes, graphs, trees and detail panes have separate navigation. |
| Secret details | [Request tests](schema.rs) bind one key to the selected summary. The [desktop adapter](../src/live/native.rs) checks text, binary and stale versions against a synthetic TLS API. The [browser checks](../README.md#secret-details) cover masking, cancellation, copy, errors, focus and rotation. | Browser tests use a simulated clipboard. Native clipboard, window activation and real-cluster checks remain outstanding. |
| Pod inspector | [Connected interactions](connected.mjs) exercise Overview, container state, configuration, [event ordering](inspection.rs), virtual scrolling through 2,000 synthetic events, log following, YAML copy feedback and keyboard fallback, [metric history](history.rs), time labels, keyboard inspection and denied reads. | Synthetic history and permission responses cannot establish cloud account behavior. |
| Cluster and network data | The connected tests cover Cluster Info, Nodes, controller and selector totals, autoscalers, Gateway relationships and grouped route matches. | Permission gaps can leave totals incomplete. Routing usage follows selected Pods and does not measure network traffic. |
| Optional volume browser | [Binding tests](volumes.rs), [tree tests](files.rs), a [desktop helper lifecycle test](../src/live/native.rs) and [browser interactions](connected.mjs) cover consent, a private window, file reads, extension and cleanup. | Synthetic fixtures. Real storage, admission policy and [cleanup](../../../docs/guides/acceptance.md#verify-volume-cleanup) require separate acceptance. |
| Optional port forwarding | [Target checks](local_access.rs), desktop loopback echo and [browser checks](../README.md#optional-port-forwarding) cover port selection, auto-assignment, web opening, owner invalidation and stop. | Enabled in standard desktop and local web builds. Hosted sessions refuse forwarding. Real-cluster forwarding remains unverified. |
| Optional Pod Files | [Directory tests](local_access.rs), [tree and paging tests](files.rs), desktop consent checks and [browser checks](../README.md#optional-pod-files) cover folder expansion, highlighted YAML, preview paging, hidden entries, refresh, container switching, cancellation and operator denial. | Synthetic fixtures. Real-cluster access remains unverified. |
| Optional Pod shells | [Terminal tests](terminal.rs), desktop TLS echo and [browser checks](../README.md#optional-pod-shells) cover framing, mouse modes, local selection, scrollback, keyboard tab navigation, tab isolation, resize, exit and cleanup. | Desktop and local web only. Real exec, platform clipboard behavior, accessibility and full terminal emulation remain unverified. |
| Optional workload actions | [Confirmation tests](workload_actions.rs), a desktop scale fixture and [browser checks](../README.md#optional-workload-actions) exercise Deployment and StatefulSet commands, dismissal of a scale status and replacement of a deletion status with a restart alert. | Separate build switch. Live mutations and visual parity remain unverified. |
| Optional YAML editor | [Session tests](yaml_edit.rs), the desktop adapter fixture and [browser checks](../README.md#optional-yaml-editor) cover live draft search, changed lines, validation errors, caret restoration, keyboard discard confirmation, delayed no-change replies, undo, field labels, grouped server changes, conflict resolution by original index, keyboard scrolling and separate confirmation for local and server reviews. | Requires an enabled build and host permission. Live writes and full editor parity remain unverified. |
| CronJobs and FluxCD | Browser tests exercise calendar navigation, source trees, graphs and nested releases. Rust tests cover [schedule boundaries](calendar.rs) and [graph budgets](flux_graph.rs). | Graphs can be partial. Calendar results describe projected starts. |

On macOS, the combined desktop build launched with an empty temporary home directory. A window capture showed the three system controls alongside the brand in the 42-point Connections header. The window configuration test compares minimum dimensions with the main desktop configuration. A macOS test window entered native full screen and restored its previous width after a click on Exit Full Screen. The logo moved to the 12-point inset. The icon read back from AppKit matched the bundled desktop artwork in shape and colors after system rendering. Windows runtime checks, manual resizing and title bar dragging still need verification.

Local web layout checks passed in Chromium, Firefox and WebKit. Each test loaded a saved profile, resized both sidebar modes and the inspector, reset the inspector and launched a new tab after a concurrent setting change. Dragging across 910 pixels in either direction saved only the original sidebar mode. The standalone server check also verified the sidebar change on disk in a temporary local profile.

A Chrome run loaded the combined browser build from the root of a standalone GPUI server using an isolated profile and a synthetic TLS API serving 10,000 Pods. It loaded a single WebAssembly module, filtered to the last Pod and opened details, logs, events, metrics and YAML.

A Chrome run against the local server and a synthetic TLS API serving 10,000 Pods verified directory listing, recursive size, a text preview and TCP echo through an automatically assigned loopback port. Stopping the listener returned an empty list. No real cluster was used.

An additional Chrome run used the local server with a temporary profile and a synthetic TLS API serving 10,000 Pods. Filtering to one Pod and launching a terminal opened one exec stream. The fixture received a resize and the expected input, echoed the text and returned a successful exit. This was a functional check. It did not measure terminal performance.

See the [connected verification guide](../README.md#verify-connected-behavior) for memory measurements, scope and commands. The synthetic timing tables above do not measure a connected deployment.

## Distribution checks

The 20 December 2026 [intake review](../../../docs/open-source-policy.md#gpui-preview-intake) accounts for all 738 registry entries in the [full inventory](../README.md#review-the-full-dependency-inventory). Of these, 685 have matching records, five are limited to specific library builds, 21 to lockfile inventory and two to identifiers. The other 25 are held. No archive or declaration mismatches were found.

The 277 GPUI-specific decisions include 18 for inventory only and five for limited library builds. The [17 additional SDK holds](../../../policy/gpui-intake/sdk-holds.json) record primary terms and credits separately. The [active graph check](../README.md#check-dependency-intake) exits with status 1 because the Apple Silicon build includes held and restricted dependencies. Targets share versions. The library-only column counts entries within their reviewed features.

| Target | Active registry entries | Missing | Library only | Restricted | Apple holds |
| --- | ---: | ---: | ---: | ---: | ---: |
| Apple Silicon | 443 | 0 | 3 | 3 | 20 |
| Windows x64 | 410 | 0 | 2 | 0 | 0 |
| Browser WebAssembly | 294 | 0 | 4 | 0 | 0 |

The final four Windows entries have records. SeaHash 4.1.0 and `svg_fmt` 0.4.5 have exact MIT decisions. GPUI 0.3.0 and `read-fonts` 0.41.0 have limited library decisions that exclude the animated example and manual test fixtures. The browser also uses two other limited `read-fonts` versions. On Apple Silicon the `winnow` 0.7.15 decision excludes the documentation feature and parser example.

The [desktop build check](../README.md#check-a-native-desktop-build) matched 522 registry compiler artifacts to 443 registry versions on Apple Silicon. None of the seven complete GPUI example images and test font files appeared verbatim in that executable. The comparison cannot exclude partial or transformed content. Windows requires a separate native run.

The [internal macOS check](../../../docs/open-source-policy.md#internal-macos-development) passed for 23 exact versions on a controlled Apple Silicon Mac. The two checks produced the same executable hash, asset results and set of compiler units. The internal decision covers 23 libraries and three required build scripts for development and testing. It does not extend to release builds for distribution.

The [direct Apple Silicon DMG decision](../../../docs/open-source-policy.md#direct-apple-silicon-dmg) covers the 20 active held versions and three restricted libraries for that channel only. A fresh private app review verified 378 normal versions, 443 active archives and 522 compiler units. The scan included one shared build dependency and 56 additional runtime identifiers. The embedded build metadata added 17 identifiers with no compiler units. Both MPL source archives passed checksum verification. The wider release checks remain in force.

The [hosted image](../../../docs/guides/hosted.md#test-the-standalone-gpui-image) now serves GPUI at the root. Local HTTPS checks passed during migration. The GPUI-only authenticated fixture verified the sign-in callback, a paged snapshot, user isolation, watch updates and logout. The local macOS package passed its ad hoc signature and architecture checks. The local Mac package opened a visible window. The [native PR checks](../../../docs/guides/acceptance.md#gpui-verification-on-27-december-2026) exercised both desktops with synthetic data. Installation and launch of signed release packages still need separate checks on clean systems.

The connected resource table exposes a bounded set of accessible rows in Chromium, Firefox and WebKit. Checks covered a single row, sorting, a newly inserted row, selection, clipping and modal dismissal. The 10,000-Pod paging check kept fewer than 50 rows in the browser accessibility view. This covers the table semantics only. Manual screen reader checks and Safari on a supported Mac remain open.

GPUI is the current client. Real-cluster validation, accessibility and platform coverage remain open. Dependency intake and local smoke tests do not authorize packaging or distribution. Follow the [release checks](../../../docs/releasing.md) for any proposed release.
