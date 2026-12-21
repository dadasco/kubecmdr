# Pod lab

Throwaway GPUI 0.3.0 performance experiment for kubecmdr at `301b62b`. This is a separate Cargo workspace with no production entry point. Never connect it to a cluster. The sole data source is a sequence of synthetic one-container Pods.

## What we learned

One Rust view runs on macOS and in single-threaded WebAssembly. At 10,000 Pods it built 20 visible rows and finished 120 scheduled updates within the 12-second window on both targets. The React reference mounted 10,000 rows and fell behind. Keep investigating the shared Rust UI. First, validate an incremental model with realistic object sizes, changing sort keys, inserts, deletes, replacements and reconnection. These measurements do not establish how much improvement comes from GPUI alone.

### Measurements

Apple M5 Pro, 48 GiB, Rust 1.100.1, Chrome 159.0.8154.108 headless, release builds at 1200 × 800. Each cell below is the median of three fresh runs at 10,000 Pods. The [individual measurements](measurements.csv) include single runs for the other sizes and a separate stream test.

| Target and UI | First list | Search | Clear | 60 scroll steps | 10 updates | RSS | CPU time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| macOS React + Tauri | 870 ms | 232 ms | 785 ms | 992 ms | 1,382 ms | 359 MiB | 0.83 s |
| macOS GPUI | 69 ms | 17 ms | 17 ms | 500 ms | 167 ms | 150 MiB | 0.23 s |
| Chrome React | 842 ms | 199 ms | 812 ms | 985 ms | 1,795 ms | 2,162 MiB | 5.62 s |
| Chrome GPUI | 63 ms | 47 ms | 23 ms | 1,000 ms | 333 ms | 229 MiB | 0.72 s |

| Synthetic Pods | macOS React first list | macOS GPUI first list | Chrome React first list | Chrome GPUI first list |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 100 ms | 65 ms | 102 ms | 51 ms |
| 10,000 | 870 ms | 69 ms | 842 ms | 63 ms |
| 50,000 | 10,170 ms | 152 ms | 7,422 ms, stopped later | 174 ms |
| 100,000 | 22,815 ms | 252 ms | Stopped before first list | 273 ms |

The Chrome reference exceeded the harness's 5 GiB renderer RSS threshold at 50,000 and 100,000 Pods. It was stopped at the next sample. Those runs are incomplete. GPUI at 100,000 Pods used 546 MiB in Chrome and 655 MiB on macOS by the distinct measures below. The GPUI WASM file alone was 15.0 MB uncompressed or 4.36 MB gzipped. Remote download and cold startup deserve a separate test.

In the separate 10,000-Pod run, 120 status changes were due 100 ms apart beginning at time zero. With two frame callbacks after each change, completion took 11.92 s in macOS GPUI, 11.95 s in Chrome GPUI, 16.36 s in macOS React and 19.38 s in Chrome React. This is a short test of how well each UI keeps pace. It does not test hours of watch activity or leaks.

### Interpretation

- The reference uses the current React App, explorer, useRows, query and projection code, bundled with Vite. Its fixture host avoids real credentials and requests. A minimal Tauri shell runs the same Rust project function via IPC. Chrome uses the current WASM adapter. Both receive synthetic frames directly in JavaScript, excluding network and watch transport.
- GPUI retains the original resource state and projected rows in Rust. It uses the repository's reducer, initial projection and single-resource projection. Synthetic names sort in index order and identities stay fixed, so a change can replace one row directly. Filtering scans cached names. The simpler table omits metrics, actions and other application features.
- In an isolated native test with 10,000 Pods and 120 upserts, rebuilding all rows after each update took a median 1,429 ms across three runs. Updating a known row took 0.51 ms total. Final state and rows matched. That test includes no UI, JSON transport or general-purpose index maintenance. The result supports optimizing projection independently of the UI choice.
- First list starts after synthetic object construction and ends after rows are present and a frame callback advances. This is a proxy for visibility. It excludes process startup, download and fixture generation. Search enters the full string `000007` in one operation. Clearing restores all Pods. Scrolling moves three rows per callback, 180 rows total. macOS GPUI callbacks ran near 120 Hz and the other cases near 60 Hz. Scroll and watch timings include that pacing. Chrome showed similar scroll times for both views. The normal GPUI run also processes a separate 1,000-update model burst before reporting completion.
- macOS uses the main executable's peak RSS and user plus system CPU from `/usr/bin/time -l`. Tauri's WebKit helpers are excluded, so total desktop memory and CPU savings remain unknown. Chrome uses the largest renderer's RSS at completion and summed renderer CPU seconds from an isolated browser. Neither includes separate GPU processes. Memory includes allocation and garbage collection effects. Stress cases had one run and some overlapped other work. Treat these numbers as directional.
- Browser validation used Chrome on macOS over loopback with the app's script, style and connection restrictions on the GPUI page. Windows, Safari, Firefox, deployed browser sessions, authentication, terminal input, graphs, complex YAML, accessibility and platform parity remain unverified. No distribution or dependency approval is implied.

## Try it locally

From the checkout root, use Rust with the wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.130. The macOS build uses runtime shader compilation. The script expects Cargo's standard registry layout and takes the Inter font and its SIL license from the locked cosmic-text package.

```sh
bash spikes/gpui/build.sh
target/lab/release/pod-lab
python3 -m http.server 4187 --bind 127.0.0.1 --directory target/site/lab
```

Open [the local browser view](http://127.0.0.1:4187/). The desktop and web views start with 10,000 Pods. Choose a size, type a name, clear with Escape, click Name to reverse the sort, and select a row for details. Pause or resume the feed in the top bar. The footer displays model timing only. Switching to a large snapshot constructs it synchronously and may pause input.

## Reproduce the comparison

Use the repository's Node and npm versions, installed Chrome and Python 3 on macOS. Run each command from the root of a fresh isolated checkout. The reference build uses the repository's test fixture with spy wrappers removed. Both build outputs stay local. The spike has separate lockfiles and is outside the product build.

```sh
npm ci --ignore-scripts --no-audit
npm install --prefix target/browser --ignore-scripts --no-audit playwright-core@1.66.1
bash spikes/gpui/build.sh --reference
cargo test --locked --release --manifest-path spikes/gpui/Cargo.toml -- --include-ignored --nocapture
cargo test --locked -p kubecmdr-model
python3 spikes/gpui/native.py lab 1000 10000 50000 100000 10000 10000
python3 spikes/gpui/native.py ref 1000 10000 50000 100000 10000 10000
node spikes/gpui/chrome.mjs lab 1000 10000 50000 100000 10000 10000
node spikes/gpui/chrome.mjs ref 1000 10000 50000 100000 10000 10000
POD_STREAM=1 python3 spikes/gpui/native.py lab 10000
POD_STREAM=1 python3 spikes/gpui/native.py ref 10000
POD_STREAM=1 node spikes/gpui/chrome.mjs lab 10000
POD_STREAM=1 node spikes/gpui/chrome.mjs ref 10000
```

The drivers print per-run results and have a 90-second limit per case. Check completion markers and memory stops individually. Large reference runs can use multiple GiB. The Chrome driver saves screenshots in the ignored target directory. The macOS toolchain emitted a debug-symbol stripping warning for missing libLLVM during this experiment. Executables built and ran successfully.
