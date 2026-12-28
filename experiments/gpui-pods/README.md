# GPUI resource explorer

GPUI is the desktop, local web and hosted web client. Use `npm run dev` to start the full desktop app or `npm run build:web` for the full browser build. This directory has two separate executables. Only `kubecmdr-gpui` connects to a profile. The `gpui-pods` benchmark uses synthetic data exclusively.

## Connected preview

Follow the [workstation setup](../../CONTRIBUTING.md#prepare-a-workstation) and run `npm ci` at the repository root. Install the [WebAssembly tools](../../README.md#build-the-browser-ui) for browser builds. On Windows, use Developer PowerShell for the native [Cargo build](../../docs/guides/windows.md#build-and-verification) or npm commands. The compatibility scripts ending in `.sh` require Bash.

```sh
npm run build:desktop
experiments/gpui-pods/target/release/kubecmdr-gpui
```

The same npm command works in PowerShell. To run the Windows launch checks and start directly with Cargo from the repository root, use the commands below. The release executable uses the Windows GUI subsystem. Debug builds keep the console for diagnostics.

```powershell
cargo test --manifest-path experiments/gpui-pods/Cargo.toml --release --locked --all-features --test windows_desktop
cargo run --manifest-path experiments/gpui-pods/Cargo.toml --release --locked --all-features --bin kubecmdr-gpui
```

The desktop executable reads the existing Desktop profile. If CARGO_TARGET_DIR is set, use its release directory instead. The app lists configured contexts, saved connections and Google projects. Select a context or choose a project, cluster and endpoint to connect. Use the [cluster menu](#cluster-menu) to save or switch connections. Choose **Disconnect** to return to the chooser.

Build the browser assets before running the server. It serves the same client at `/`, `/index.html` and `/assets/gpui.html`.

```sh
npm run build:web
cargo run --locked -p kubecmdr-server -- local
```

Open the private, single-use link printed in the terminal. The local server uses its separate profile. Use the [hosted image checks](../../docs/guides/hosted.md#test-the-standalone-gpui-image) for a synthetic HTTPS proxy.

If the renderer fails to load, the browser releases its tab and displays a startup error. Fix the build and open a fresh link. Use `node tests/connected.mjs --startup-failure` in this directory to simulate a failed initialization.

Open the hosted server at its root URL. Hosted sign-in started in GPUI returns to the GPUI explorer. GPUI links the model directly, so the browser loads a single WebAssembly module. Never publish private launch links, captures of real workloads or credentials.

On macOS, look for kubecmdr in the Dock while the app is running. On Windows, check the taskbar and window icon.

The main desktop window opens at 1200 × 800 with a 740 × 540 minimum. On macOS, double-click the empty part of the top bar on Connections or in the explorer to maximize the window. Double-click again to restore its previous size. In full screen, the logo moves left when the window controls disappear. Click **Exit Full Screen** at the right of the header to return to the window. Move the pointer to the top edge to reveal the native controls. Windows uses a standard title bar. The browser continues to adapt to smaller viewports.

### Local desktop packages

Run `npm run bundle:gpui -- --full` from the repository root after `npm ci`. Omit `--full` for the read-only defaults. The script prints a new path under `target/gpui-preview-*` on each build. It uses the Tauri CLI to package the native GPUI executable. The preview has its own app identifier and **still uses the Desktop profile**. Test with an isolated account when checking startup or credentials.

- On Apple Silicon the output is an ad hoc signed **kubecmdr GPUI.app**. The script checks its signature, architecture, files and linked libraries.
- On Windows x64 the command builds a portable executable and an NSIS installer with SHA-256 files. It runs the GUI subsystem and icon checks. The installer skips the WebView2 runtime because the GPUI window is native.

Use these local packages for development only. The command removes release OAuth and signing variables from its build environment. The packages have no notarization or Windows release signature. Check the [release guide](../../docs/releasing.md) for the controls required before distribution.

### Check dependency intake

After installing npm dependencies, run the following from the repository root. Populate an empty Cargo cache first with `cargo fetch --manifest-path experiments/gpui-pods/Cargo.toml --locked`.

```sh
node --test experiments/gpui-pods/tests/intake.test.mjs experiments/gpui-pods/tests/inventory.test.mjs experiments/gpui-pods/tests/notices.test.mjs
node experiments/gpui-pods/tests/intake.mjs
```

Both the intake check and the full inventory read the application policy and the [separate GPUI decisions](../../docs/open-source-policy.md#gpui-preview-intake). The checker limits additional license alternatives to explicitly reviewed package versions. The [SDK evidence](../../policy/gpui-intake/sdk-holds.json) appears in a separate section of the private notice report. These declarations stay on hold for distribution even when every archive check passes. Preview records cannot replace application approvals or override Apple holds or restricted scopes.

The second command reads the locked normal and build graphs offline for Apple Silicon, Windows x64 and browser WebAssembly with all preview features. It prints a JSON list of active package versions missing from the repository policy, checksum or feature mismatches, restricted scopes and Apple holds. For `vte` 0.15.0 each occurrence must report the reviewed `default,std` features. Enabling the separately licensed ANSI module requires another review. The desktop and browser build commands check the normal and build graph before compiling. They reject inventory-only dependencies and feature changes to each library-only package, including repeated occurrences. They also check the emitted compiler units before accepting build output. An entry marked `lockfile-only` in the inventory requires another review if it appears in a normal or build graph. The intake check reports such entries as restricted. Any finding sets exit status 1. See [current findings](tests/parity.md#distribution-checks). The report excludes unused lock entries and development-only edges. Release review still requires complete inventories, notices, compiler and payload scans under the [open source policy](../../docs/open-source-policy.md).

A `libraryOnly` entry covers only the exact registry source and feature set in the [compiler rules](../../scripts/compiler.mjs). The inventory labels it `library-only`. The desktop and web build commands check all matching Cargo artifacts. A library may use its required build script only when explicitly listed. Examples, test units and changed features fail the check. These entries remain ineligible for distribution. The graph result alone cannot verify compiler output.

### Check a native desktop build

On Apple Silicon or Windows x64 with the MSVC Rust toolchain, run the [desktop check](tests/desktop-intake.mjs) from the root after populating the Cargo cache. Keep the output private.

```sh
node experiments/gpui-pods/tests/desktop-intake.mjs
```

This command builds the full desktop client offline for the explicit host target. It checks Cargo's final status, the application profile and the executable header. It compares every registry artifact with the locked graph and requires a library or proc macro for each active registry version. The JSON report includes the lock and executable hashes, compiler features and intake findings. A build script alone cannot satisfy coverage. Missing evidence stops report generation. The check also verifies the cached GPUI 0.3.0 archive against the lock and uses system `tar` to compare seven complete example images and test font files with the executable. It records file names, hashes and match results. Inspect partial or transformed assets and test data constructed in code separately. Any complete match or outstanding intake finding gives exit status 1 even when compilation succeeds. This diagnostic leaves release approval and the normal build unchanged.

For [internal development](../../docs/open-source-policy.md#internal-macos-development) on a controlled Apple Silicon Mac only, run the following command separately.

```sh
node experiments/gpui-pods/tests/desktop-intake.mjs --internal-macos
```

It verifies the exact locked checksums, graph features, archive notices and compiler units against the internal policy. The report keeps all distribution findings under `intake` and lists the covered and outstanding internal entries under `internal`. The current check verifies 23 versions and 26 units, including build scripts for `gpui_platform_apple`, `objc-sys` and `objc2` 0.6.5. This mode still fails for unmet internal checks, missing decisions, mismatches and complete asset matches. A passing result supplies no release evidence. Use the original command for the standard check.

### Inspect preview notices

From the repository root, use the populated Cargo cache and system `tar` to generate a private report for the [reviewed GPUI versions](../../policy/gpui-intake/dependencies.json).

```sh
node experiments/gpui-pods/tests/notices.mjs
```

The [notice check](tests/notices.mjs) verifies each archive against its lock and policy checksums before unpacking it in a temporary directory. It checks the package declaration, combines root and nested notices with the [reviewed credits](../../policy/gpui-intake/attributions.json), and replaces `target/gpui-preview-notices.txt` in UTF-8 only after the whole set passes. A failed check leaves the previous report in place. For project credits it compares the listed authors and repository with Cargo.toml, checks inherited project URLs in README.md and preserves both REUSE copyright lines from `.reuse/dep5`. For MIT choices on slash declarations the checker verifies the exact README or source file hash and the explicit offer inside it. For the four packages reviewed under both MIT and Apache-2.0, the notice check requires both original files to match their individual hashes and to appear in the report. The report includes author lists, alternative grants in `UNLICENSE` and notices named after individual assets. The four media records restricted to lockfile inventory must each reference the verified AOM patent text. The checker decodes the top-level `PATENTS` file from `rav1e` 0.8.1 as Windows-1252. It rejects malformed UTF-8 in other supplemental archive files. Inspect embedded source headers and generated assets separately. For shared Apple entries the checker reconstructs the combined notices and credits from the GPUI archives and application catalog, then verifies them against the application pins. Other application records, unreviewed packages, advisory findings and actual release payloads are outside this report.

### Review the full dependency inventory

From the repository root, run the [inventory generator](tests/inventory.mjs) with the default crates.io cache populated for the entire preview lockfile. Keep the output private.

```sh
node -e "require('node:fs').mkdirSync('target', {recursive:true})"
node experiments/gpui-pods/tests/inventory.mjs > target/gpui.cdx.json
```

To prepare the [MPL source review](../../docs/releasing.md), add `--stage-mpl` before the redirection. This uses system `tar` to compare each archive’s package name, version and license declaration with the Cargo metadata. It then copies every original MPL-2.0 crate, including build tools and inactive versions, into a fresh private directory under `target`. The command prints the directory on standard error and keeps the inventory on standard output. Inspect the included license, extraction instructions and checksums. Compare generated and modified sources with the actual distribution separately.

This offline command reconciles Cargo metadata with every locked identity and checks the SHA-256 of every registry archive. Missing or inconsistent inputs stop generation. Each CycloneDX component includes its declared license when available and a `kubecmdr:intake` property. A matching record covers the version, checksum, declaration and scope only. Check the records against trusted main. Keep missing or mismatched records, Apple holds and scope restrictions open for review.

Target properties distinguish normal edges excluding host proc macros from entries found only when including build dependencies and proc macros. A crate can have both roles and will then show as normal. A missing target property means the package was absent from that graph. A declared build script can exist in either group. Use the private inventory with the [pinned advisory scanner](../../docs/open-source-policy.md#maintain-the-attribution-catalog). Inspect notices and embedded assets inside the verified archives separately. Successful generation grants no distribution approval.

### Trace macOS platform dependencies

After a GPUI upgrade, check which backend requests each [restricted binding](../../docs/open-source-policy.md#cargo-inventory-restrictions). Run this from the repository root with the preview cache populated. Use the versions from the [preview lockfile](Cargo.lock) if they change.

```sh
cargo tree --manifest-path experiments/gpui-pods/Cargo.toml --locked --offline --all-features --target aarch64-apple-darwin --edges normal,build --invert objc2-core-graphics@0.3.2 --invert objc2-core-text@0.3.2 --invert objc2-user-notifications@0.3.2
```

In GPUI 0.3.0 the window and Metal renderer use Core Graphics. The macOS backend compiles the User Notifications bindings even when the app never sends a notification. Both dependencies remain in the graph without the preview's direct AppKit dependencies. Core Text comes through `font-kit`. Keep that feature enabled because the macOS backend otherwise uses `NoopTextSystem` and renders no text.

For any proposed backend change, compare the full graphs on all three targets and the native compiler records. Verify that text still renders in Connections, the explorer and the console. Check Apple holds separately from binding restrictions. Keep the notice and credit comparison private and retain the distribution block until the [policy review](../../docs/open-source-policy.md#record-a-license-decision) covers the actual compiled inputs.

### Combined development build

For parity testing, build all six optional workflows together. This includes YAML editing, workload restart, scaling and deletion, Pod shells, port forwarding, Pod files and persistent volume browsing. **These features can change live resources.** Use synthetic profiles for verification. The existing permission checks and confirmation dialogs still apply. The standard `npm run dev`, `npm run build:desktop` and `npm run build:web` commands enable all six. To test read-only access, run `npm run build:gpui -- both` without feature overrides.

```sh
npm run build:gpui -- --print-features --full
npm run build:gpui -- both --full
cargo run --locked -p kubecmdr-server -- local
```

Use these npm commands from the repository root in PowerShell or a macOS shell. The older `build-live.sh` commands call the same [builder](../../scripts/build-gpui.mjs). Substitute `desktop` or `web` for `both` to build one target. Explicit flags override the combined option. For example, `GPUI_WORKLOAD_ACTIONS=0 GPUI_YAML_EDITS=0 bash experiments/gpui-pods/build-live.sh web --full` leaves those two workflows out. The remaining features can still have side effects. Run `bash experiments/gpui-pods/tests/build-profile.sh` to check the resolved options without launching the app.

The connected browser checks use installed Chrome and intercepted responses. Install the test driver once from `experiments/gpui-pods`.

```sh
npm install --prefix ../../target/browser --ignore-scripts --no-audit playwright-core@1.66.1
```

To check that the client hides unavailable actions, clear the six feature overrides and run `npm run build:gpui -- web` from the repository root. From `experiments/gpui-pods`, run each check against that read-only bundle.

```sh
node tests/connected.mjs --yaml-disabled
node tests/connected.mjs --actions-disabled
node tests/connected.mjs --access-disabled
node tests/connected.mjs --shells-disabled
```

Restore the full browser bundle with `npm run build:web` at the root. Rebuild and restart the local server to embed it.

For a combined build, run `node tests/connected.mjs --yaml-edit --with-files` from the preview directory. Use `--with-files` with the other YAML checks too, since the Files tab changes the position of YAML.

### Browser keyboard feedback

When you move focus in the browser, the page announces the current control through a status region. This includes shared buttons, connection choices, text fields and the name, namespace and status of a selected resource. Arrow keys move the selection in the resource table. The cluster switcher, namespace picker and Google project and cluster lists announce the highlighted option, including its position in long Google lists. The status region contains one label at a time and clears on session expiry. It does not expose a navigable copy of the entire canvas. Desktop uses GPUI’s native accessibility support.

Screen readers can browse the resource table by column, including the sort direction, selected row, row position and total size. The browser exposes only the rows rendered by GPUI. Use the explorer’s arrow keys or scroll the list to reach further rows. The table leaves the accessibility tree when a dialog covers it. This read-only table adds no tab stops. The canvas still handles selection and sorting.

### About kubecmdr

Select the kubecmdr logo on Connections or in the resource explorer to see the application version, license and third-party notices. On desktop, About opens in a separate window. Selecting the logo again brings that window forward. On macOS, use **kubecmdr → About kubecmdr** or **Help → About kubecmdr**. **File → Close Window** closes the active window. Edit commands follow the focused text field, YAML editor or Pod shell. Use View to toggle full screen and Window to minimize or zoom. Closing the explorer closes About.

On local and hosted web, About opens over the current screen. Use **Tab** to move between Close and the license. Scroll with the arrow keys, Page Up, Page Down, Home or End. Press **Escape** or select **Close** to return to the same view. An incoming Save cluster prompt waits until About closes.

Run `node tests/connected.mjs --about` for the chooser, an open Pod inspector and a narrow hosted window. Run `node tests/connected.mjs --clusters` for a connection that completes while About is open. The browser build includes Fira Mono for the notices and ships its license alongside the Inter license.

### Connections screen

On expiry, GPUI clears the canvas and unloads the WebAssembly instance. Hosted users can choose **Reopen kubecmdr**. For local web, press Enter in the server terminal and open a fresh link. The session-ended page does not start another session.

Before hosted sign-in, Connections shows the Google panel expanded. Select **Sign in with Google** to leave the page for the provider. A failed start offers a retry without exposing local credentials or cluster controls. Run `node tests/connected.mjs --hosted-login` for the synthetic sign-in, rejected destination and retry checks.

Open a saved cluster directly or expand **Kubeconfig** to choose a context under its source file. Each context shows its default namespace when available. Choose an account to browse projects and cluster endpoints. Larger lists include a search field. Use **Reload connections** inside a provider after updating the profile. A failed connection leaves the choices available.

For **Google Kubernetes Engine**, select a project or type its ID and choose **Find clusters**. Selecting a result fills in the location and cluster name. Choose DNS or IP when both are available. If project or cluster discovery fails or some locations are unreachable, enter the details yourself. Your account still needs access. While connecting, the fields are locked. If the connection fails, you can retry or edit the details. **Add cluster** keeps the current inventory open until you choose **Connect**.

Press **Down** from the project field to browse suggestions. Use **Tab** to reach the cluster list, **Up** and **Down** to move, **Home** or **End** to jump and **Enter** or **Space** to select. A checkmark identifies the selected result. If you scroll past the keyboard cursor, focus follows the nearest fully visible row. Hover over a shortened name to see the full text.

Desktop and local web use separate profiles. Each profile keeps its own changes.

- Expand **Google Sign-In** to start or cancel authorization. If your browser keeps the Google tab open after cancellation, close it. On desktop, open **Advanced** to import a Google Desktop OAuth client JSON or switch back to a built-in client when available.
- Expand **Application Default Credentials (ADC)** and check the displayed file before choosing **Use ADC**. Desktop can select an `authorized_user` JSON file or a trusted kubeconfig using native file dialogs.
- For local web, supply any custom files at server startup using [local web options](../../docs/guides/local-web.md) such as `--oauth-client FILE`, `--adc FILE` and `--kubeconfig FILE`.
- In **Kubeconfig**, review the OIDC storage setting for each eligible file. Saving refreshed tokens to the file lets other tools reuse credentials for all OIDC users in that file. Leave it off to keep new tokens private.
- To remove an account, choose the trash icon, check the account and provider, then choose **Forget account**. This removes its saved connections and disconnects sessions using this account in this app. External files stay in place.

For [OIDC kubeconfigs](../../docs/guides/oidc.md), check the context and issuer before choosing **Sign in with browser**. You can also renew credentials externally and choose **Reload kubeconfig**. **Cancel** returns to Connections. A temporary outage offers **Retry**. If the host could only keep new credentials in memory, check file access and secure storage, then choose **Retry save** before quitting.

An active session can show a sign-in or storage warning while watches continue. Choose the warning to disconnect and recover. A revoked binding disconnects automatically and clears the old cluster view. A token without refresh support needs a new sign-in when it expires.

Hosted sessions show Google accounts and **Sign out**. The YAML indicator reflects the current build and host capability. After connecting, hover over the shield to see the enabled preview features. At narrow widths the cluster name shortens and Sign out uses an icon.

#### Cluster menu

Select the cluster name in the header to switch to a saved cluster or another kubeconfig context. Use the arrow keys, Home and End to navigate, Enter to select or Escape to close. Switching disconnects the current cluster and closes its active tools.

- **Save current cluster…** accepts a display name. Leave it blank to keep the cluster or context name. If saving fails, reopen the form to retry with the submitted name.
- **Manage clusters…** lets you rename a saved entry, change its context within the same source file or confirm removal. These changes leave the current connection, credentials and kubeconfig files intact.
- **Add cluster…** keeps the current view open while you browse. Choosing a new target switches connections and offers to save it.
- **Disconnect** returns to Connections. Hosted saved entries stay in this tab until reload or sign-out.
- On hosted web, **Sign out** in the header ends the hosted session, including other tabs. You can sign out from the explorer or Connections. Close any edit or workload dialog first. If the server does not confirm sign-out, the explorer clears the open cluster and offers a retry.

Run `node tests/connected.mjs --clusters` to exercise these controls with simulated local and hosted profiles, including a failed save, a pending write and identity loss during sign-in.

#### Connections checks

Run `node tests/connected.mjs --connections` from this directory after building the connected web preview. The test uses synthetic accounts and contexts, captures desktop-width and narrow views and checks recovery from a connection failure and unavailable capabilities. Run `node tests/connected.mjs --credentials` for sign-in, cancellation, account removal, ADC activation, OIDC conflicts and hosted sign-out with simulated host replies.

Run `node tests/connected.mjs --recovery` to check OIDC sign-in, late cancellation, reconnects and save failures with simulated replies. The browser test never opens a real provider.

The browser uses a 40 KiB Latin subset of Inter for chooser headings. The [generator](fonts/semibold.py) derives it from the pinned cosmic-text 0.19.0 `fonts/InterVariable.ttf` and verifies the input digest. To reproduce it with FontTools 4.61.1, run `python3 fonts/semibold.py PATH_TO_INTER_VARIABLE_TTF`. The [Inter license](fonts/Inter-LICENSE) ships with the web preview. Normal builds use the checked-in face and do not require Python.

### Exploring resources

The connected explorer supports discovery, name filtering, sorting, namespace selection, refresh, incremental watches and a resizable inspector. Open the namespace picker with a click or an arrow key on the toolbar button. Type in **Find namespace** and press Enter to toggle a match. If discovery is denied, selected names remain available and you can enter another name manually.

- Use Up and Down to cycle through search, **All namespaces** and the choices. Space toggles a checkbox. **All namespaces** clears the selection.
- If you scroll the focused checkbox out of view, the first Space or Enter brings it back. Press again to toggle it.
- Escape closes the picker and returns focus to the toolbar button. Closing the picker cancels outstanding discovery.

Generic kinds show their API group and version. Configuration headers stay visible even when the list is empty. The Status column on generic resources appears when a visible row has a status. Select a Secret to see its type and sorted key names. GPUI renders only visible keys. The read-only build omits editing, workload actions, shells, forwarding and file operations. The host enforces authorization independently of the UI.

Open **Cluster → FluxCD** when a supported namespaced Flux API is discovered. The tree spans all namespaces. Counts include Flux objects once each. Expand a source, Kustomization, HelmRelease or controller to trace its children. Choose a resource name for details. Secret and undiscovered resource names have no detail action. Unlinked objects lack a reachable source or form a cycle.

Tab to the tree. Use Up and Down to move, Home and End for the first and last object, Right and Left to expand or collapse, and Enter to inspect. Refresh retries failed reads. The tree refreshes automatically every 30 seconds when no read is pending. A stale warning marks retained results. Reconnect to retry incomplete discovery. The tree stops at 64 levels of nesting, 100,000 visible entries or 12 MiB of paths and issue text. Collapse other branches to make room.

Choose **Graph** on a Kustomization or HelmRelease, or press G on its tree row. Each card shows health and scope. Ownership arrows and reference arrows describe the snapshot. A selector match does not prove that traffic flows. The graph groups sibling Pods and inactive ReplicaSets. Select a stack to expand it or choose **Expand** on a HelmRelease to load its inventory. Close a selected member's inspector before collapsing its group.

Search by name or namespace and filter by kind and status. Enter in the search field advances to a match, including inside collapsed groups. Shift+Enter goes back. On the canvas, arrow keys move between matches, Enter inspects and Space expands or collapses a group or release. Drag the background to pan, scroll to zoom, or select a position on the minimap. Plus and minus change zoom. Zero fits the overview down to the minimum readable scale. Use **Back** to return to the tree.

Graph refresh runs every 30 seconds while the tree is paused. Partial results may omit live resources. The inspector stays bound to its original UID until removal, replacement or a complete result excludes it. The preview limits combined release inventories to 64,000 nodes, 128,000 links and 64,000 issues. It renders visible cards and up to 2,048 connections touching those cards. Large overviews sample the minimap.

Open **CronJobs** and choose **Calendar** for a local Monday-to-Sunday view of planned starts. The calendar uses the list's namespace and name filters. Choose a week and select an hour for individual starts and frequent jobs. Use arrow keys in the grid, Enter to inspect and Escape to close the hour. Tab reaches scrollable lists. The heatmap excludes regular intervals of 15 minutes or less. Suspended jobs are skipped. Actual run times can differ from the schedule.

The view supports five cron fields, named months and weekdays, lists, ranges, steps and standard hourly through yearly aliases. Jobs without a time zone show a UTC assumption warning. An unsupported schedule or zone marks the counts as incomplete. Missing local hours are skipped and repeated hours show their UTC offsets.

When you scroll down a resource table, watch updates and relists keep nearby rows in view. If the first three rows in view all disappear, the table keeps the previous scroll position where possible. At the top, you always see new first rows. Filtering, sorting and keyboard navigation take precedence. The Containers column fits the widest Pod in the filtered list and shrinks again after a delete or update.

The Age column updates in seconds, minutes, hours or days. The one-second timer checks the next visible label change and sample expiry. An expanded inspector hides the table and stops age-driven redraws. Live watches, metrics and other updates continue independently.

Hover over a condition badge to see its value. A false Ready condition is red. False Degraded, Failed and Stalled conditions are green. An unknown value is gray. An empty status shows a dash.

Use **Filter resources** to search the sidebar by resource name, API group or version. Discovered kinds are grouped by API group. When a group has several versions of a kind, the version stays visible while filtering. Use the up and down arrows in the filter to highlight a kind and Enter to open it. With the sidebar hidden, the resource picker offers the same filtering and keyboard controls.

Hover over a shortened resource name, namespace or configuration value to read the full text. Use **Tab** and **Shift+Tab** to move between column headings. The table scrolls horizontally to reveal the focused heading. Press **Enter** to sort.

In the Pods table, hover over a container icon or tab to it for the name, role, state, reason when available and restart count. The icons group application, init and ephemeral containers. **Escape** dismisses the focused tooltip. A missing container restart count is unknown. The Pod total sums reported restarts. Empty Ports and Controlled by cells sort last in either direction.

Select a row to fetch an Overview and read-only YAML for that object. The heading reflects the current watch. The body and YAML show the same timestamped snapshot. Use the inspector refresh button to update it. Pods also have Containers, Networking, Storage and Scheduling tabs. Treat manifests, annotations and events as sensitive.

Open **Events** to see events for the selected UID. Pods show the newest event first, with its time, type, source and count. Other resources keep the server order and show the time next to the reason. Focus the event list to scroll with the arrow keys, Page Up, Page Down, Home or End. If a refresh fails, the last result stays visible with a warning until you retry.

Pod Overview shows the Pod, its configuration and conditions side by side when space allows. An unscheduled Pod offers **View events**. For a failing container, **Inspect** opens that container and closes the others. Both actions move keyboard focus to the destination tab. Use Tab or Shift+Tab to reach tabs outside the visible area.

Overview lists the first 12 labels and annotations in each group. Choose **Show more** to scroll through the rest. Long values and the last applied configuration start collapsed. **Show value** opens a scrollable block. Use Tab to focus a group or block, then the arrow keys, Page Up, Page Down, Home or End. Switching tabs or refreshing collapses expanded values. Small JSON objects and arrays are indented without rewriting number or string tokens. Large, deeply nested and malformed values use the original text.

Logs, read-only YAML, the YAML draft and review values, and Pod and volume file previews share the shell’s dark background and 11 px monospace text with 17 px line spacing. The panels have rounded corners. Line numbers take only the space needed for the largest number in the document, filtered results or current file page. Review highlights removed values in red and added values in green.

Drag across text to select it in Logs, YAML, the YAML draft or a file preview. Press **Cmd+C** on macOS or **Ctrl+C** on Windows to copy. In read-only views, **Shift+click** extends a selection and **Escape** clears it. You can also Tab into the text and use **Cmd+A** or **Ctrl+A**. Select All includes offscreen rows, respects the current filter and stops at the end of the current file page. Line numbers and visual wrapping stay out of the clipboard. Use **Copy YAML** for the full document even when filtered.

While following logs, Select All stops at the last byte received when you select. Copy promptly because a selection clears when older output leaves the retained log buffer.

In YAML and Logs, press **Cmd+F** or **Ctrl+F** to search for up to 4,096 UTF-8 bytes of literal text. **Find** highlights literal matches and keeps the surrounding lines visible. Press **Enter** or **Shift+Enter** to move between results, use **Aa** to match case and **Escape** to clear. **Filter** shows only matching lines. YAML keeps the original line numbers, including when a long line spans several rows of up to 4,096 characters. Keys, values and comments have distinct syntax colors. Large or densely formatted documents switch to plain text and retain search highlighting. **Copy YAML** always copies the complete host document, including lines hidden by the filter.

The YAML tab shows **Edit YAML** when editing is available and **Copy YAML** beside it. In a narrow window, look for the pencil and copy icons. If your browser blocks clipboard access, the viewer selects the YAML. Press **Cmd+C** or **Ctrl+C** while the selection is highlighted. **Escape**, moving focus, changing tabs or refreshing clears the selection. The manifest may contain sensitive values and the clipboard can retain them after the panel closes.

Networking lists Pod and host addresses, DNS settings, aliases and port bindings. Storage pairs each volume with its mounts and devices. Use the keyboard or wheel to scroll large volume lists and long values. Storage shows reference names and selected public fields for projected sources and CSI drivers. Unknown drivers show their type only. This filtering applies to the Storage tab. Treat the full Pod YAML as sensitive. Scheduling separates placement from constraints, including required and preferred affinity rules.

In Containers, expand an application, init, sidecar or ephemeral container for its runtime, health and configuration. The first failing container opens automatically. Use Current logs, Previous logs or View metrics to follow that container into the corresponding tab. Environment literals in this view stay hidden until you select Reveal. Opening another literal, collapsing a container, refreshing or leaving the tab hides them again. Secret and ConfigMap references show names and keys only. The full YAML can still contain sensitive literals.

Open Logs to read the last 200 lines for a container. Search highlights stay visible in the console. Switch between Current and Previous instance. Follow streams new output for the current instance until you stop or leave Logs. The view retains at most 2,000 lines and 1 MiB. If a single line exceeds that limit, the first visible row can start partway through the line. Wrap lines persists in the layout preferences. Wide characters such as Chinese ideographs use two columns when wrapping. For supported Chinese, Japanese and Korean characters missing from the bundled fonts, GPUI uses the browser’s installed fonts. Run `node tests/connected.mjs --console-wrap` to check reflow and horizontal search with synthetic logs. Very long lines break after 4,096 characters even with wrapping off.

Copy all lines includes the entire retained output in Find. Copy matching lines includes every filtered line, including those outside the viewport. Both preserve original line endings. Treat log output as sensitive.

Open Cluster → Info for node readiness, CPU and memory totals, workload status charts and a virtualized node table. Stale and undated samples are excluded from totals. A percentage requires complete reporting and known capacity. Select a ring segment or its status label to open the corresponding list across all namespaces. Use the status chip to remove the filter. Changing resource kinds also clears the filter.

The Nodes table shows IP address, kubelet version, schedulability, readiness and warnings. Hover over the first warning to see all active conditions. CPU and memory show usage over allocatable cores and GiB. Purple marks requests and orange marks limits. Hover for totals, partial limits and percentages above capacity. The explorer requests cluster and workload summaries every 30 seconds while Nodes or Info is open. The workload summary can list Pods and controllers across namespaces. A dash means a value is unavailable. Denied metrics leave known capacity visible.

The Pod table polls the Metrics API every 15 seconds when available. Scope changes and refreshes cancel outstanding reads. CPU is displayed in millicores and memory in MiB. A dash means usage is unknown, including missing permissions, stale data and incomplete samples for running containers. The Pod watch continues independently.

Deployment, ReplicaSet, StatefulSet, DaemonSet, Job and CronJob rows total their running Pods. Namespace, ResourceQuota and LimitRange rows show the namespace total. Hover over the CPU or memory bar for requests, limits and scale. The full bar represents the combined limit when available. Otherwise it represents the higher of requests and peak visible usage.

Service, NetworkPolicy and PodDisruptionBudget rows count matching running Pods in their namespace. Services without selectors and ExternalName Services have no usage. The policy views support v1 label selectors. An empty policy selector matches all Pods in the namespace. A missing selector matches none.

ConfigMap and Secret rows count a running Pod once even when several containers or volumes reference the same name. The supporting watch reads typed references such as environment sources, image pull secrets and projected volumes. It ignores literal values. The Secret list continues to use key summaries and never requests Secret values.

Open **Network → Routes** to group Ingress, HTTPRoute and GRPCRoute matches by hostname. This view appears when discovery reports at least one supported API. Search by hostname, path, method, backend, source or parent. Select a matcher for addresses, listener evidence, conditions, filters and weights. **Open source** opens the resource inspector. The route projection hides header values. The separate source manifest can contain sensitive data.

Routes takes a snapshot on entry, namespace change and refresh. A partial inventory warning identifies missing inputs or a limit. Narrow the scope if the list reaches 64,000 matches. CPU and memory follow matching Service backends, counting each running Pod once per hostname. Sorting by either column keeps each hostname together. Large lists render only the rows in view.

Ingress, HTTPRoute and GRPCRoute tables also need Service list and watch access. Usage describes Pods selected by backend Services. It does not measure routed traffic. Paths and Services sharing a Pod count it once per route. Redirect rules and zero-weight backends contribute nothing. A route in a selected namespace can name a Service in another namespace. HTTPRoute and GRPCRoute reads follow the backend namespaces of matching rows as you search. The host applies its existing namespace filtering rules.

These views need permission to list and watch Pods in the selected scope and read their metrics. Deployment and CronJob views also use ReplicaSets and Jobs respectively. If a supporting list is denied, the main table remains available without usage. If a supporting watch is denied, the warning indicates that membership and readings need manual refresh. Incomplete readings and samples older than two minutes leave a dash.

HorizontalPodAutoscaler and VerticalPodAutoscaler rows show running Pod totals in the target namespace. Workload selectors take precedence over controller ownership. Without a selector, a Deployment includes its ReplicaSets and a CronJob includes its Jobs. Custom targets match direct Pod owners without listing the custom resource. If a workload list is denied, independent totals remain available. Refresh to retry.

Gateway rows need cluster-wide read access to the discovered HTTPRoute and GRPCRoute resources. GatewayClass also uses Gateways. IngressClass uses Ingresses and falls back to the legacy class annotation when the class field is absent. A current rejection for the selected Gateway section and port excludes that attachment. Shared Pods count once per Gateway or class. If any required list fails, the table stays available without a partial total. Filtering away every row stops these supporting watches.

Open Metrics for a selected Pod to see millicores and memory working set per container. This tab refreshes every 30 seconds. Both the Metrics tab and Cluster Info keep up to 240 checks from the last hour while open. The timestamps below each chart show the start and end of the displayed interval. Each dot marks a reading. Missing or partial readings leave gaps in the line and shading. Point at a chart or press **Tab** to focus it. In a narrow view, keyboard focus scrolls the chart into view. Use the arrow keys, **Home** and **End** to inspect readings. The caption shows the time and value or **No data** for a missing reading. Escape clears the chart cursor.

On Google connections, Cluster Info and Pod Metrics request an hour of Cloud Monitoring history in one-minute intervals. Cluster charts show ready nodes, CPU cores and GiB of memory. Choose Live to cancel history reads and display local readings. Missing history falls back to live data. The per-container table always uses the Metrics API. If access is denied, use Refresh after resolving permissions.

An identity check failure returns to the chooser. The live target ignores fixture parameters and has no benchmark telemetry.

### Panel settings

The local web client reads sidebar visibility, both sidebar widths and the details height from the [same server profile](../../docs/guides/local-web.md#choose-a-connection) for this browser. Changes apply to new tabs, including after a server restart on another port. Existing tabs keep their own layout. A drag saves on release or when the sidebar switches between docked and overlay modes. The two widths stay independent. Double-clicking a divider resets that panel. A failed save leaves the current tab usable.

Desktop uses the separate `.kubecmdr-gpui-layout` file. Hosted web and browser log wrapping use `kubecmdr-gpui-layout` in browser storage. Run `node tests/connected.mjs --layout` to check a local profile, resizing, resets, changes from another tab and a fresh launch.

### Secret details

Select a core Secret to see its namespace, name, type and key names. Values stay masked. Choose **Reveal** beside a key to request just that value with your current permissions. **Cancel** stops waiting for a response. **Hide** masks the value again. A new key replaces the previous one. Binary data appears as labeled base64.

The 30-second limit starts when you request the value. Losing window focus, hiding the browser tab, refreshing the list or receiving a different Secret version also clears the disclosure. **Copy** puts the exact text or base64 on the system clipboard. Clipboard contents can outlive the disclosure. The Secret panel has no general details, Events or YAML requests.

Run `node tests/connected.mjs --secrets` with the connected browser build to test with synthetic data and a simulated clipboard. Add `--timers` to check the full timeout.

### Optional YAML editor

To try the editor, replace the connected build step above with the following command at the repository root. Add `desktop` or `web` to build just one target. Rebuild the server after changing the web assets. This build **can change resources** using the connected account. Use a disposable test environment.

```sh
GPUI_YAML_EDITS=1 bash experiments/gpui-pods/build-live.sh
```

Open a resource and choose **YAML → Edit YAML**. The host must allow editing. The engine rechecks the object and excludes Secrets. Confirm the cluster, namespace and name in the heading. Green line numbers mark unsaved changes, including the boundary of a deletion. Tab inserts two spaces. Ctrl+Z or Cmd+Z undoes an edit. The editor rejects input that would increase the draft beyond 1 MiB.

Press **Ctrl+F** or **Cmd+F** to search the current draft. Matches update as you type. Use **Aa** to match case, **Enter** or **Shift+Enter** to move between matches and **Escape** in the search field to clear the query. Searching keeps the editor selection and undo history intact. Large or densely formatted drafts use plain text with search highlights. The query limit is 4,096 UTF-8 bytes.

With unsaved changes, **Cancel** or **Escape** from the draft opens **Discard your changes?** over the editor. **Keep editing** has focus. Press **Escape** to keep the draft, or use **Tab** to reach **Discard changes**. After you leave the editor, focus returns to **Edit YAML** when available.

On desktop, confirming a window close or the app’s **Quit** command completes that request. Apply must finish before either can proceed. System termination, including **Quit** from the macOS Dock, can bypass the prompt. In a browser, leaving the page uses the browser’s own warning. If you open the prompt during a review that finds no changes, keeping the draft lets you copy it. Reopen the editor to make changes.

If **Review changes** finds a YAML error, read the message above the footer status. When the parser identifies a line and column, the editor marks the line number in red and places the cursor at the error. Correct the draft and choose **Review changes** again. Editing clears the error marker.

**Review changes** requests a Kubernetes dry run when needed. Confirm the resource and cluster again. Each field shows its old and new values. The review groups **Additional server changes** below your edits. Use the arrow keys, Page Up, Page Down, Home or End to read a long review. Tab to a field and use Left and Right to read wide values. Inspect each field before choosing **Apply**. Use **Back to editor** to revise the draft.

Both review modes explain that Apply sets [`kubecmdr.io/last-edited-at`](../../docs/guides/yaml-editing.md#latest-yaml-edit-time) using the Kubernetes API server time. The key stays out of editable YAML and the field count. Check the returned YAML after Apply to see the timestamp. Reviewing or cancelling leaves the saved time unchanged.

If the API response lacks a valid Date header or the server preview changes the timestamp, the editor keeps your draft and explains why the change stopped. Review again after the server issue is resolved. If you added the managed key yourself, remove it before reviewing.

**Local review only** means kubecmdr could not verify the API server for an eligible namespaced resource. The [local comparison](../../docs/guides/yaml-editing.md#local-review-only) sends no patch. **Apply without preview** sends a live change that the server may reject or modify. Choose **Back to editor** if you need a server preview. A change to the review mode or local patch requires a new confirmation.

If a field conflicts, compare **Original**, **Current** and **Draft**. Choose **Use current value** to keep the live value in your draft. Under **Edits changed by Kubernetes**, compare your draft with the Kubernetes preview and revise those edits in the editor. Apply stays disabled until you have a review without conflicts. A changed or expired review needs fresh confirmation. If the result is uncertain, check the resource before trying again. Copy a draft before closing a stale editor. Authentication loss can end the session without saving.

For isolated verification, run the following in `experiments/gpui-pods` after the enabled build. The desktop adapter test uses a temporary profile and a loopback Kubernetes fixture. The browser tests intercept host requests. With the read-only browser build, run `node tests/connected.mjs --yaml-disabled` to check that host permission alone cannot enable editing.

```sh
cargo test --locked --release --features yaml-edits
node tests/connected.mjs --yaml-edit
node tests/connected.mjs --yaml-invalid
node tests/connected.mjs --yaml-time
node tests/connected.mjs --yaml-discard
node tests/connected.mjs --yaml-find
node tests/connected.mjs --yaml-find-long
node tests/connected.mjs --yaml-long
node tests/connected.mjs --yaml-local
node tests/connected.mjs --yaml-denied
node tests/connected.mjs --yaml-stall
```

Run `bash build-live.sh` with the flag unset to restore the read-only builds. Rebuild and restart the feature-enabled server to replace previously embedded assets.

### Optional workload actions

Build from the repository root with `GPUI_WORKLOAD_ACTIONS=1 bash experiments/gpui-pods/build-live.sh`. This switch is independent of `GPUI_YAML_EDITS`. Rebuild the feature-enabled server for the web preview. Use a disposable environment. **These actions can stop or delete workloads and may lead to data loss.**

Open the three-dot **Actions** menu at the end of an apps/v1 Deployment or StatefulSet row. The menu targets that row even if the inspector shows another workload. Tab to a row’s menu button and press Enter to open it. Use Up and Down to move between permitted commands. Escape dismisses the menu or cancels a confirmation. You can also use **Actions** in the inspector for the selected workload.

Each command gets its own permission check. A late reply preserves the highlighted command. Verify the cluster, namespace and name before confirming. The confirmation buttons include the target and relevant warnings in their accessible names.

- **Restart** updates the Pod template. Paused deployments, rolling update partitions and the StatefulSet OnDelete strategy affect replacement.
- **Scale** loads the current count and version. Scaling to zero stops all replicas. Scaling down a StatefulSet can delete persistent volume claims under its retention policy.
- **Delete** requires typing the name exactly. Deletion affects managed resources and may also remove claims.

If the watch becomes stale, reopen the dialog after refreshing. If a submission times out, check the workload before trying again. After submission, the dialog closes and the list refreshes automatically. A green message above the table means Kubernetes accepted the request. An amber alert explains a failure or an uncertain result. Both messages use the same layout and wrap on narrow screens. Use **Dismiss notification** to clear it. Changing resource, namespace scope or connection also clears it. To restore all workflows, clear the feature overrides, run `npm run build:gpui -- both --full` at the root and rebuild the server.

From `experiments/gpui-pods`, run `cargo test --locked --release --features workload-actions` against the temporary profile. Use `node tests/connected.mjs --workload-actions` with the enabled browser build and `node tests/connected.mjs --actions-disabled` with the read-only browser build. Both use a synthetic host.

### Optional port forwarding

Standard builds include forwarding on macOS, Windows and local web. Hosted web keeps forwarding disabled. To test forwarding alone, run `GPUI_PORT_FORWARDS=1 bash experiments/gpui-pods/build-live.sh` from the repository root. For local web, rebuild and restart the server to embed the new client. Availability follows the host capability.

1. In Pods or Services, select a TCP port. Scroll the Ports cell horizontally to reach additional ports. UDP and other protocols have no forwarding action.
2. Check the cluster, namespace, resource and remote port. Leave the local port blank for automatic assignment or enter a value from 1 through 65535. Select TCP, HTTP or HTTPS. Web ports can open automatically if you choose that option.
3. Choose **Start forwarding**. **Other processes on this computer can access the listener** on `127.0.0.1`. Forward trusted applications only.
4. Select the active port or open **Network → Port Forwards** to copy the local address, open an active web port or stop forwarding. Browser pop-up blocking can prevent automatic opening. If the reply is lost, check the list before trying again.

If a listener fails in the background, its message appears above the workspace. Select the × beside the message to dismiss it here and in Port Forwards. Other listeners keep running. Scroll the alert area if several listeners stop together. Tab and Shift+Tab bring the focused dismiss button into view.

Run `node tests/connected.mjs --forward-alerts` to check a background failure, individual dismissal and refresh in a synthetic local session.

For [permissions and session lifetime](../../docs/guides/local-web.md#port-forwarding), the existing host rules apply. Disconnecting or switching clusters stops the forwards.

### Optional Pod Files

Run `GPUI_POD_FILES=1 bash experiments/gpui-pods/build-live.sh`. You can combine this switch with `GPUI_PORT_FORWARDS=1`. Rebuild and restart the feature-enabled server for the web preview. Hosted sessions also require [operator approval](../../docs/guides/hosted.md#pod-files).

Select a Pod and open **Files**. Review the warning before choosing **Enable Files**. This permits Kubernetes exec for all accessible containers on this connection until disconnect. **Even reads can run untrusted image code and reveal mounted Secrets or service account tokens.** Use trusted workloads only. [Pod Files requirements](../../README.md#pod-files) cover permissions and compatible utilities.

- Choose a running Linux container. Expand folders in the tree to browse several branches without losing the current preview. Select a folder to list its contents. Use the path above the list to move back. **Show hidden** includes dotfiles. Each listing holds at most 5,000 entries or 2 MiB. The summary counts visible immediate entries.
- Select a regular file for a text preview up to 1 MiB. Use **Previous** and **Next** to read 500 lines at a time. YAML files use syntax highlighting. Binary files show a notice. Links and special files show metadata only. Refresh rechecks the parent listing before repeating a preview.
- **Calculate total size** requests recursive disk usage including hidden files and nested mounts. **Cancel** stops waiting. A remote utility can continue after cancellation. Changing container, refreshing the Pod or leaving the tab releases the prior request.

The tree loads folders on demand and reuses their listings until refreshed. Refreshing a folder clears its cached descendants. Changing containers clears the tree and preview. Container files and [volumes](#optional-volume-browser) share the view. Their permissions and sessions remain separate.

From `experiments/gpui-pods`, run `cargo test --locked --release --features port-forwards,pod-files`. Use `node tests/connected.mjs --forwards` and `node tests/connected.mjs --files` with both switches enabled. Rebuild with `npm run build:gpui -- web` at the root with no feature overrides. Return to `experiments/gpui-pods` and run `node tests/connected.mjs --access-disabled`. These checks use synthetic hosts.

### Optional volume browser

Build with `GPUI_VOLUME_BROWSER=1 bash experiments/gpui-pods/build-live.sh`. If a child renderer fails to initialize, it releases its private channel and clears the unused ticket. Run `node tests/connected.mjs --volume-startup` here to check that the parent can finish cleanup while the child still displays the startup error. You can also set `GPUI_PORT_FORWARDS=1` and `GPUI_POD_FILES=1`. Rebuild and restart the [preview server](#connected-preview) for browser access. Hosted sessions require [operator approval](../../docs/guides/hosted.md#volume-browser) and support bound volumes only.

1. Open **Storage → PersistentVolumes** or **PersistentVolumeClaims**. Choose **… → Browse Files** beside a row. Opening the same binding from either list focuses its existing window.
2. Check the cluster, namespace, claim, volume, active consumers and helper image. Review the [permissions and storage risks](../../README.md#browse-persistent-volumes). **Read-only applies to the mount.** Your account creates a temporary Job and the helper can see the entire claim. A missing PriorityClass may require separate approval for a lasting cluster-wide change.
3. Choose **Open browser**. Allow pop-ups in the browser. Use the tree, path bar, **Show hidden** and **Refresh** to inspect folders. Select a regular file for a preview up to 1 MiB. Links and special files show metadata only. Large text previews use pages of 500 lines. **Extend** adds 30 minutes when the server permits it.
4. Choose **End session** or close the window. On macOS, **File → Close Window** (Command-W) also closes the active volume browser. If cleanup is pending, check the named Job. For a [released volume](../../README.md#browse-a-released-volume), confirm the recovery namespace and replacement of the stale claim reference separately. Check both the Job and temporary PVC after interruption. **Verify the PV still uses Retain before removing the PVC.** See [cleanup verification](../../docs/guides/acceptance.md#verify-volume-cleanup).

Run `cargo test --locked --release --features volume-browser` and `node tests/connected.mjs --volumes` from `experiments/gpui-pods` with the enabled web bundle. The desktop tests use a local simulated Kubernetes API. The browser checks use a synthetic host and a separate window. Use the read-only browser build to check that the action disappears.

### Optional Pod shells

From the repository root, run `GPUI_POD_SHELLS=1 bash experiments/gpui-pods/build-live.sh`. Rebuild and restart the feature-enabled server for the local web preview. This option is independent of YAML editing and workload actions. Hosted web keeps shells disabled. Use `npm run build:gpui -- both` with no overrides for a read-only build.

**A shell can change the container and access its data and credentials.** Use a disposable environment. Follow the [Pod shell prerequisites](../../README.md#pod-shells). In Pods, select a Pod, open Containers and expand a running container. Choose **Start Pod Shell**. Verify the cluster, namespace, Pod and container in the dock before typing or pasting. Local web allows two active sessions.

- Each tab shows the Pod and container. Duplicate sessions are numbered. Focus a tab and use Left, Right, Home or End to move between tabs. Enter activates the focused tab. Delete closes it.
- Tab sends completion. Shift+Tab leaves the terminal. Drag to select text. Use the wheel or Shift+Page Up and Shift+Page Down to read shell history without sending input to the container. When a terminal program requests mouse input, hold Shift to keep selection and scrolling local. Use platform copy and paste shortcuts. Ctrl+C interrupts the running process when the shortcut is not copying a selection.
- Drag the top edge of the dock or focus it and use Up and Down. Home sets the minimum height and End sets the maximum. Maximize keeps the cluster header visible. Collapse shows the session count. A collapsed or background shell remains connected while you browse other resources.
- Close each tab when done. A connection change or loss of identity drops sessions. The client never reconnects a shell automatically. Closing the stream cannot guarantee that remote processes exit.

The Rust terminal keeps 2,000 scrollback rows per tab. Programs that request focus reporting receive the current state and changes when you enter or leave their terminal. It reports mouse buttons, movement and wheel events in cells or logical pixels according to the mode requested by the program. Hold Shift to select text locally. It ignores remote clipboard requests, hyperlinks and title changes. The preview does not implement all xterm escape sequences or terminal search.

From `experiments/gpui-pods`, run `cargo test --locked --release --features pod-shells` for the terminal model and local TLS fixture. Run `node tests/connected.mjs --shells` with the enabled browser bundle and `node tests/connected.mjs --shells-disabled` with the read-only browser bundle. Both use a synthetic host.

### Verify connected behavior

When testing a build that includes Pod Files, add `--with-files` to the connected checks. For example, `node tests/connected.mjs --with-files --configuration` accounts for the Files tab when navigating from Storage to its page and long values.

Run `node tests/connected.mjs --trends` for Pod Metrics, `--info` for the cluster dashboard and `--info-cloud` for one-hour history, keyboard inspection and fallback to live readings.

Run `node tests/connected.mjs --events` to check a synthetic 2,000-event response, visible row formatting, keyboard navigation, narrow layouts, failed refreshes and replacement results.

Run `node tests/connected.mjs --yaml-copy` with the connected browser build. Rebuild with `GPUI_POD_FILES=1` and repeat to check the tab order with Files next to YAML. The fixture checks clipboard feedback, the keyboard fallback, filtered content and stale replies using synthetic YAML and a simulated clipboard.

Run `node tests/connected.mjs --scalers` to check target changes, denied workload reads, refresh and cancellation with 10,000 synthetic Pods. Run `cargo test --locked --release --test workload_usage repeated_targets -- --nocapture` to time three membership and usage updates for 1,000 autoscalers sharing a CronJob with 10,000 Jobs.

Run `node tests/connected.mjs --parents` for Gateways and classes with 10,000 synthetic Pods. This covers manual snapshots, denied access to one route kind, empty search results and cancellation while loading.

Run `node tests/connected.mjs --route-table` to check the combined view with 10,000 hostnames and 10,000 synthetic Pods. This covers search, inspection, narrow keyboard navigation, partial and duplicate snapshots, retry and cancellation. Run `cargo test --release --locked --test workload_usage shared_rule_hostnames -- --nocapture` to time grouping and four searches with 16 shared backends.

Run `node tests/connected.mjs --routes` to check cross-namespace backend changes, incomplete readings, search and cancellation. The Rust suite includes 1,000 Ingress rows pointing to the same Service and 10,000 synthetic Pods.

Run `node tests/connected.mjs --selectors` to check Service selector changes, policy matches, ConfigMap and Secret references and usage bars across 10,000 synthetic Pods. The Rust selector tests include 1,000 Services sharing a label across 10,000 Pods.

Run `node tests/connected.mjs --related` for ownership, permissions and cancellation with 10,000 synthetic Pods. Use `--related-timers` to verify that denying a supporting watch stops automatic metrics reads while the main list stays live.

Run `node tests/connected.mjs --info` to check a dashboard with 10,000 synthetic nodes, status drilldowns, narrow windows and cancellation. Run `node tests/connected.mjs --info-cloud` for cluster history, keyboard inspection, denied access and switching to Live. Use `--cloud-timers` to check two real polling intervals with synthetic responses. Use `--info-timers` to check a 30-second automatic refresh with stalled reads. Run `node tests/connected.mjs --namespaces` for the 10,000-namespace picker, including manual entry and cancellation. Run `node tests/connected.mjs --catalog` to exercise a synthetic discovery result with 10,000 extra kinds in the sidebar, picker and narrow overlay. Only visible menu rows are rendered. On an Apple Silicon Mac, six alternating Chrome runs with 3,000 extra kinds compared the current virtual list to `693787a`. Median WebAssembly memory capacity after scrolling fell from 80.0 to 41.7 MiB. The median time from issuing a 320-pixel wheel input through two animation callbacks fell from 83 to 67 ms. Each run used 15 measured inputs following two warmups. These figures include browser automation overhead. Memory capacity measures the WebAssembly buffer, excluding Chrome process memory.

Pass `--node-timers` to `node tests/connected.mjs` to verify that stalled workload reads time out while usage keeps refreshing. This adds about a minute. Pass `--timers` to `node tests/connected.mjs` to include two additional minutes of Chrome checks for real polling intervals and suppressed retries after a simulated access denial.

Run `cargo test --release --locked --test inventory typing_a_name -- --ignored --nocapture` to measure a search on 100,000 synthetic Pods sorted by restart count. The probe types all ten prefixes of `api-099999` into the connected Rust inventory and checks each result count. On an M5 Pro, the five-run median for the full sequence fell from 83.0 ms at `5127088` with the same probe to 8.3 ms when narrowing reused the sorted matches. Timings exclude loading, clearing the search, browser input and rendering. The [browser suite](tests/browser.mjs) also exercises backspace and recovery from zero matches while sorted.

Run `node tests/inventory-memory.mjs` to check the connected inventory with 1,000 and 10,000 synthetic Pods. Pass `50000 100000` to test larger sizes on a machine with enough free memory. The script always measures a fresh 1,000-Pod inventory first. After replacing a larger list with 1,000 Pods it checks that retained allocations are at most 10% above that baseline.

The [standalone example](examples/inventory_memory.rs) counts outstanding Rust allocation requests on native Rust and Node WebAssembly. The full peak covers projection of an already materialized snapshot. The modeled paged peak includes constructing one page of up to 256 decoded objects at a time. Both count the old and new buffers during reallocation. At 100,000 Pods on an Apple Silicon Mac, retained allocations after projection fell from 210.75 to 88.44 MiB natively and 129.92 to 60.27 MiB in WebAssembly compared with `83e853c`. After a smaller replacement, 0.90 and 0.61 MiB remained respectively. The initial snapshots still occupied about 705 and 458 MiB. This check excludes transport, rendering, allocator overhead, unused WebAssembly pages and process RSS.

The separate secondary inventory measurement uses the same 100,000 inputs. It kept the 90,688 qualifying Pods in 26.11 MiB natively and 20.05 MiB in WebAssembly. This measures only retained Rust allocations for the supporting watch before metrics arrive. With three labels per Pod, the separate Service watch retained 28.96 MiB natively and 22.90 MiB in WebAssembly.

Connected views use [snapshot pages](../../crates/cluster/src/watch/snapshot.rs). Only after all scopes succeed does the engine release the encoded pages. The original 60 MiB list budget remains in force. Each page holds at most 256 objects and targets 1 MiB. A single larger resource may exceed that size. The desktop worker and browser build a replacement in Rust one page at a time. Interrupted refreshes leave the previous list in place. The browser also supports older full-snapshot servers.

Run `node tests/connected.mjs --paging` to compare three paths in one Chrome release build. **Full** transfers the entire list to WebAssembly at once. **Bridge** splits a full response in JavaScript. **Transport** receives separate page frames. The [test harness](tests/paging.mjs) measures from subscription to the first usage request after list installation and records the longest animation callback gap through the following frame. Each paged load and refresh of 10,000 synthetic Pods must read exactly 40 pages.

| Three-run median on Apple Silicon | Full | Bridge | Transport |
| --- | ---: | ---: | ---: |
| Initial load | 107 ms | 84 ms | 88 ms |
| Refresh | 107 ms | 97 ms | 89 ms |
| Longest callback gap during refresh | 51 ms | 18 ms | 18 ms |
| WebAssembly memory capacity after refresh | 69.3 MiB | 41.7 MiB | 41.7 MiB |

Chrome memory capacity excludes JavaScript and other renderer allocations. Timing includes the synthetic transport and excludes physical display presentation. The modeled page peak above covers only the isolated Rust projection. It excludes the encoded snapshot held by the host and the previous visible inventory. Test again on the target machine before making a cutover decision.

A separate macOS loopback check used the same debug server build for six interleaved Chrome sessions. The synthetic TLS API returned 10,000 Pods over 20 Kubernetes pages, then served usage data and a single inspector. The client received 40 frames in paged mode. With the opt-in header omitted, the same server sent one full snapshot. Median peak server RSS sampled every 50 ms across three runs per mode was 107.73 MiB for full snapshots and 84.66 MiB for pages. These are server process samples on one development machine. They exclude Chrome and the synthetic API process.

To time the Rust inventory update separately, run `cargo test --locked --release --features live --test usage -- --ignored --nocapture` in this directory. The test applies three synthetic batches of 10,000 Pods sorted by CPU, first in one namespace and then across 50 namespaces. The second repeats the first and the third changes the values. The reported times exclude network, decoding and rendering.

Run `node tests/log-tail.mjs` here to compare the Rust log buffer on the native target and in Node WebAssembly. Each result is the median of five runs including the initial 1 MiB input, optional filter setup, appends and fetching the last wrapped row after each append. At commit `14f0db8`, with 512 filtered 256-byte appends on an Apple Silicon Mac, elapsed time fell from 28.6 to 1.5 ms on native Rust and from 173.1 to 2.4 ms in Node compared with commit `77d8a59`. These measurements exclude networking and rendering. The dense Find case starts with a million matches and appends eight more chunks. It measures the initial search as well as incremental updates. Trimming through the middle of a multi-character match may still require rescanning the first line.

From this directory, after building web and installing the Chrome test dependency below, run the following checks. The native tests need loopback sockets. The Chrome test intercepts requests with synthetic local and hosted replies.

```sh
cargo test --release --locked --features live
node tests/connected.mjs
cargo test --manifest-path ../../Cargo.toml --locked -p kubecmdr-server --lib
```

A passing synthetic run does not demonstrate production memory savings, accessibility parity, Windows compatibility or support across browsers. Keep the experiment out of release artifacts.

## Synthetic Pods preview

Use the repository's [workstation setup](../../CONTRIBUTING.md#prepare-a-workstation), including npm ci, a current Rust toolchain, the wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.130. Run these commands in this directory with Bash. Use a separate absolute target path if overriding CARGO_TARGET_DIR.

```sh
export CARGO_TARGET_DIR="$PWD/target"
bash build.sh
"$CARGO_TARGET_DIR/release/gpui-pods" --count=10000
python3 -m http.server 4173 --bind 127.0.0.1 --directory "$CARGO_TARGET_DIR/pods-web"
```

Use port 4173 for the synthetic preview. WebKit blocks port 4190. The connected app continues to use its existing private session URL.

Open [the browser preview](http://127.0.0.1:4173/). The desktop command blocks until you close the window. Start the server in a second terminal to use both. Build artifacts are local and unshipped. On Windows use the native Rust toolchain with the [repository prerequisites](../../docs/guides/windows.md) and a Bash shell. Use the native replay below to verify the prototype independently on each desktop.

Try [stale data](http://127.0.0.1:4173/?scenario=stale), [GKE history](http://127.0.0.1:4173/?gke) or [a larger list](http://127.0.0.1:4173/?count=100000). Use the equivalent desktop arguments `--scenario=stale`, `--gke` and `--count=100000`. The default count is 10,000, bounded to 1–100,000. The default scenario is live. Other scenarios are pending, empty, denied, namespace-denied, error, expired, replacement, partial and metrics-denied. Use the last two with GKE. A stale snapshot fails its first detail refresh and can be retried. Replacement changes the selected identity after opening the panel. All log, event and metrics data is synthetic.

Select a row or use the up and down keys with the workspace focused. Escape clears a nonempty field, dismisses a picker or closes details. Use the cluster selector to switch between two synthetic contexts. Drag a divider or focus it and use arrows, Home or End. Double-click to reset. Layout preferences use the browser key `gpui-pods-fixture-layout` or the file `.kubecmdr-gpui-fixture-layout` under HOME on macOS and LOCALAPPDATA on Windows. The `test` flag bypasses preferences and logs fixture state.

### Verify synthetic behavior

```sh
cargo test --release --locked
cargo fmt -- --check
node --test tests/native-replay.test.mjs
node tests/native-replay.mjs
npm install --prefix ../../target/browser --ignore-scripts --no-audit playwright-core@1.66.1
node tests/browser.mjs
node tests/benchmark.mjs
```

For fresh performance trials, follow the [four-size check](tests/parity.md#reproduce). Rebuild the synthetic executable after running with the live feature. Keep the desktop unlocked during native trials.

The interaction suite needs the preview server above and Chrome. It writes screenshots to the repository's ignored target directory. The benchmark check evaluates recorded GPUI timings. See [measurements and remaining checks](tests/parity.md) for reproduction and limits. For additional engine checks install Firefox and WebKit with the matching Playwright CLI and run `node tests/engines.mjs`.

The [test launcher](tests/browser-engine.mjs) defaults to installed Chrome. From this directory use the Playwright builds matching the installed test dependency to repeat the checks. Keep the synthetic server running for engines.mjs and browser.mjs. Connected checks use intercepted local responses and require a connected web build.

```sh
(
  set -e
  ../../target/browser/node_modules/.bin/playwright-core install firefox webkit
  node tests/engines.mjs
  for engine in chromium firefox webkit; do
    GPUI_ENGINE="$engine" node tests/browser.mjs
    GPUI_ENGINE="$engine" node tests/connected.mjs
    GPUI_ENGINE="$engine" node tests/connected.mjs --selectors
    GPUI_ENGINE="$engine" node tests/connected.mjs --routes
    GPUI_ENGINE="$engine" node tests/connected.mjs --route-table
    GPUI_ENGINE="$engine" node tests/connected.mjs --parents
    GPUI_ENGINE="$engine" node tests/connected.mjs --scalers
    GPUI_ENGINE="$engine" node tests/connected.mjs --table
    GPUI_ENGINE="$engine" node tests/connected.mjs --anchor
    GPUI_ENGINE="$engine" node tests/connected.mjs --metadata
    GPUI_ENGINE="$engine" node tests/connected.mjs --pod-page
    GPUI_ENGINE="$engine" node tests/connected.mjs --configuration
    GPUI_ENGINE="$engine" node tests/connected.mjs --idle
    GPUI_ENGINE="$engine" node tests/connected.mjs --calendar
    GPUI_ENGINE="$engine" node tests/connected.mjs --flux
    GPUI_ENGINE="$engine" node tests/connected.mjs --graph
  done
)
```

The Firefox test process uses a disposable home directory. WebKit captures read the GPUI canvas directly because Playwright injects an inline stylesheet during its usual WebKit screenshot preparation. Tests keep the application content security policy in force. Non-Chrome screenshots go to engine-specific subdirectories under the repository target directory. Playwright WebKit coverage leaves Safari verification outstanding.

## Dependencies and notices

The separate [lockfile](Cargo.lock) records source checksums. The regex crate provides Unicode case matching for escaped literals. [GPUI and gpui_platform](https://github.com/zed-industries/gpui) 0.3.0 provide rendering and windowing. The web build embeds Inter Regular from cosmic-text 0.19.0 under the SIL Open Font License. The [54 Lucide icons](assets/lucide.json) are static SVGs rendered from the locked lucide-react 1.91.0 package with black strokes at width 1.75. Cargo embeds the same strings in desktop and web without a JavaScript icon library. Keep the [Lucide and Feather notices](assets/Lucide-LICENSE) with the artwork and check both digests in the [dependency inventory](../../policy/dependencies.json). The connected app includes the notice in About. The native synthetic executable prints it with `--icon-license`. The web builds also copy it alongside the Inter license. A GPUI-enabled server serves the notices at `/assets/gpui-Lucide-LICENSE.txt`, `/assets/gpui-Inter-LICENSE.txt` and `/assets/gpui-FiraMono-LICENSE.txt`. The desktop and browser Pod shell builds add [vt100 0.16.2](https://github.com/doy/vt100-rust) (MIT) and its parser [vte 0.15.0](https://github.com/alacritty/vte) (Apache-2.0 or MIT) to the preview lockfile. They reuse [base64 0.22.1](https://github.com/marshallpierce/rust-base64) (MIT or Apache-2.0) for shell frames. The browser build also embeds Fira Mono Medium from cosmic-text and copies its SIL Open Font License. The wheel is the project's own artwork. Complete the [intake and distribution review](../../docs/open-source-policy.md) before adoption, including transitive dependencies, native notices, compatibility and advisories.
