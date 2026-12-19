# Pods preview evidence

Local development runs on an M5 Pro, 19 December 2026. **No cutover or parity decision.** The current React desktop and browser builds remain the defaults.

## Synthetic workload

[Raw trials](measurements.jsonl) include failures. The table shows medians of three completed 10,000-Pod trials per interface. Times are milliseconds. Memory is sampled resident MiB. The native columns omit WebKit helpers and cannot establish a desktop memory saving.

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
- Timings were recorded before a subsequent selection lookup optimization and namespace keyboard fix. Repeat before relying on thresholds for a merge.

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

Save the JSON lines to a new file and pass it to `node tests/benchmark.mjs FILE`. The assertions check timing and bounded rendering only.

## Workflow evidence and outstanding checks

- Chrome passed search, sort, scroll, selection by UID, 390 px overlay, tab switching, expand and restore, snapshot retry, replacement, cluster changes, denied watch, load error, expiry and empty data. Screenshots cover 1200 × 800, 1440 × 900, widths 910 and 911, and 390 × 844. The original React reference was captured at 1200 × 800. GPUI uses Inter Regular in the browser. Weight, spacing, navigation contents, abbreviated inspector fields and small viewport behavior still differ. The canvas exposed only a textbox to the Chrome accessibility snapshot. Screen-reader parity is blocked.
- macOS ran the native window and benchmark. Manual desktop appearance, IME, clipboard, keyboard-only traversal, zoom, touch, high contrast and screen readers still need verification. Windows has no evidence. Playwright Firefox stopped during temporary profile creation. WebKit timed out before navigation committed. Safari itself remains untested. No non-Chrome browser support claim follows from the WASM build.
- The prototype covers synthetic read-only navigation and inspection. Events, logs, GKE history, container details, resource discovery, watch recovery and permission states are simplified. Full tab controls, offscreen accessibility, scroll anchoring during churn and failure recovery require further work. Files, shells, forwarding, mutations and YAML editing have no operational implementation. No real cluster access or production profile is involved.
- All other resources, hosted authentication, permissions, saved profiles, terminals, graphs, updates and packaging remain on React. Follow the [approved migration gates](../../../docs/superpowers/specs/2026-12-19-gpui-pods-explorer-design.md) before considering any change.
