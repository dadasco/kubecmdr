# GPUI Pods preview

Opt-in development application for synthetic Pods. React remains the supported interface for every host until full application parity is demonstrated and approved. This experiment has no connection to a Kubernetes cluster, kubecmdr server or credential store. It shares the portable model, source artwork and one Rust view tree across desktop and WebAssembly. No production entry point changes.

## Run locally

Use the repository's [workstation setup](../../CONTRIBUTING.md#prepare-a-workstation), including npm ci, a current Rust toolchain, the wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.130. Run these commands in this directory with Bash. Use a separate absolute target path if overriding CARGO_TARGET_DIR.

```sh
export CARGO_TARGET_DIR="$PWD/target"
bash build.sh
"$CARGO_TARGET_DIR/release/gpui-pods" --count=10000
python3 -m http.server 4190 --bind 127.0.0.1 --directory "$CARGO_TARGET_DIR/pods-web"
```

Open [the browser preview](http://127.0.0.1:4190/). The desktop command blocks until you close the window. Start the server in a second terminal to use both. Build artifacts are local and unshipped. On Windows use the native Rust toolchain with the [repository prerequisites](../../docs/guides/windows.md) and a Bash shell. Use the native replay below to verify the prototype independently on each desktop.

Try [stale data](http://127.0.0.1:4190/?scenario=stale), [GKE history](http://127.0.0.1:4190/?gke) or [a larger list](http://127.0.0.1:4190/?count=100000). Use the equivalent desktop arguments `--scenario=stale`, `--gke` and `--count=100000`. The default count is 10,000, bounded to 1–100,000. The default scenario is live. Other scenarios are pending, empty, denied, namespace-denied, error, expired, replacement, partial and metrics-denied. Use the last two with GKE. A stale snapshot fails its first detail refresh and can be retried. Replacement changes the selected identity after opening the panel. All log, event and metrics data is synthetic.

Select a row or use the up and down keys with the workspace focused. Escape clears a nonempty field, dismisses a picker or closes details. Use the cluster selector to switch between two synthetic contexts. Drag a divider or focus it and use arrows, Home or End. Double-click to reset. Layout preferences use the browser key `gpui-pods-fixture-layout` or the file `.kubecmdr-gpui-fixture-layout` under HOME on macOS and LOCALAPPDATA on Windows. The `test` flag bypasses preferences and logs fixture state.

## Verify

```sh
cargo test --release --locked
cargo fmt -- --check
node --test tests/native-replay.test.mjs
node tests/native-replay.mjs
npm install --prefix ../../target/browser --ignore-scripts --no-audit playwright-core@1.66.1
node tests/browser.mjs
node tests/benchmark.mjs
```

The interaction suite needs the preview server above and Chrome. It writes screenshots to the repository's ignored target directory. The benchmark check evaluates recorded GPUI timings. See [measurements and remaining checks](tests/parity.md) for reproduction and limits. For additional engine checks install Firefox and WebKit with the matching Playwright CLI and run `node tests/engines.mjs`.

## Dependencies and notices

The separate [lockfile](Cargo.lock) records source checksums. [GPUI and gpui_platform](https://github.com/zed-industries/gpui) 0.3.0 provide rendering and windowing. The web build embeds Inter Regular from cosmic-text 0.19.0 under the SIL Open Font License. Lucide icons come from the repository's locked lucide-react dependency. Node and React generate the SVG bytes at build time only. The web build copies the Inter and Lucide license files. The wheel is the project's own artwork. Complete the [intake and distribution review](../../docs/open-source-policy.md) before adoption, including transitive dependencies, native notices, compatibility and advisories.
