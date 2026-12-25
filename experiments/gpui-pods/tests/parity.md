# Pods preview evidence

Local development runs on an M5 Pro, 19 December 2026. **No cutover or parity decision.** The current React desktop and browser builds remain the defaults.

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

From the [preview directory](../README.md), follow the build instructions and start the GPUI server. Build the production web assets from the repository root with `npm run build:web` first. The commands below assume an absolute CARGO_TARGET_DIR and macOS. Run the server in a separate terminal. Finish generating fixtures before navigating to the reference.

```sh
bash tests/reference/build.sh 1000 10000 50000 100000
python3 -m http.server 4191 --bind 127.0.0.1 --directory "$CARGO_TARGET_DIR/pods-ref"
node tests/record.mjs Chrome gpui 10000 10000 10000 1000 50000 100000
node tests/record.mjs macOS gpui 10000 10000 10000 1000 50000 100000
node tests/record.mjs Chrome react 10000 10000 10000 1000 50000
node tests/record.mjs Chrome react 100000
cargo test --release --locked --test inventory -- --nocapture
```

For the native React trial use the existing isolated spike shell. Stop the reference server before rebuilding the smaller fixture set. The example uses a target directory relative to this experiment, as in the preview guide.

```sh
bash tests/reference/build.sh 1000 10000
mkdir -p ../../spikes/gpui/reference/icons
cp ../../src-tauri/icons/icon.png ../../spikes/gpui/reference/icons/
TAURI_CONFIG='{"build":{"frontendDist":"../../../experiments/gpui-pods/target/pods-ref"}}' cargo build --manifest-path ../../spikes/gpui/reference/Cargo.toml --release --locked --target-dir ../../target/reference
node tests/record.mjs macOS react 10000 10000 10000 1000
```

For native interaction evidence, keep the desktop unlocked. After `npm ci` at the repository root, run these commands from the preview directory on Windows and macOS with the same source revision.

```sh
cargo build --locked --release --bin gpui-pods
cargo test --locked --release
node --test tests/native-replay.test.mjs
node tests/native-replay.mjs
```

The [native parity jobs](../../../.github/workflows/parity.yml) run these checks through [the shared test script](../../../scripts/parity.mjs) on both Windows and macOS. Each job tests the standalone preview before the supported application. The private store pass skips the replay to avoid running it twice. Each launch opens the real window with 10,000 synthetic Pods. GPUI frame callbacks filter to one result, clear the filter, scroll to offset 180 and apply 120 updates. Success requires the last status change to appear in the rendered rows. This exercises the application through its controls and view model. It does not simulate OS keyboard or mouse events.

Combine the three JSON output lines from each native system with the Chrome trials. Save the combined data to a new file and pass it to `node tests/benchmark.mjs FILE`. The assertions require three revised GPUI trials with the final change visible on each platform, bound the rendered row count and verify scroll position for both desktops. The same median timing thresholds apply to Windows, macOS and Chrome. The original measurements remain in the file to preserve the comparison.

## Workflow evidence and outstanding checks

- Chrome passed search, sort, scroll, copy and cut against a test clipboard, manual multiple namespace entry after denied discovery, selection by UID, 390 px overlay, tab switching, expand and restore, snapshot retry, replacement, cluster changes, denied watch, load error, expiry and empty data. Screenshots cover 1200 × 800, 1440 × 900, widths 910 and 911, and 390 × 844. The original React reference was captured at 1200 × 800. GPUI uses Inter Regular in the browser. Weight, spacing, navigation contents, abbreviated inspector fields and small viewport behavior still differ. The canvas exposed only a textbox to the Chrome accessibility snapshot. Screen-reader parity is blocked.
- macOS ran the native window and benchmark. Manual desktop appearance, IME, clipboard, keyboard-only traversal, zoom, touch, high contrast and screen readers still need verification. Windows has native replay evidence for the 10,000-Pod interaction only. Playwright Firefox stopped during temporary profile creation. WebKit timed out before navigation committed. Safari itself remains untested. No non-Chrome browser support claim follows from the WASM build.
- The prototype covers synthetic read-only navigation and inspection. Events, logs, GKE history, container details, resource discovery, watch recovery and permission states are simplified. Full tab controls, offscreen accessibility, scroll anchoring during churn and failure recovery require further work. Files, shells, forwarding, mutations and YAML editing have no operational implementation. No real cluster access or production profile is involved.
- All other resources, hosted authentication, permissions, saved profiles, terminals, graphs, updates and packaging remain on React. Follow the [approved migration gates](../../../docs/superpowers/specs/2026-12-19-gpui-pods-explorer-design.md) before considering any change.
