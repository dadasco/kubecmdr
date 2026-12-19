# Build and test a resource view

Start with [setup](../CONTRIBUTING.md) and the [request trace](../ARCHITECTURE.md). Keep React function components typed with explicit props. Use type-only imports for [host contracts](../src/host.ts). Narrow discriminated replies before rendering and keep transport details in the adapters.

## GPUI development preview

[Build the opt-in resource explorer](../experiments/gpui-pods/README.md#connected-preview) to exercise the shared Rust view on desktop and in the browser. Keep the React implementation fully operational until application parity.

Compare [GPUI About](../experiments/gpui-pods/README.md#about-kubecmdr) with [React About](../src/About.tsx). Verify the release version against the application package, scroll to the final notice and close with the keyboard. Check that the open Pod and its watch survive. On desktop, reopen About to verify window reuse, then close the explorer and verify that About closes too.

Compare the [GPUI chooser](../experiments/gpui-pods/src/live/connections.rs) with [React Connections](../src/Connections.tsx) using synthetic profiles. Check saved names, narrow layouts, the local link warning and the hosted account view. Keep the selected source or account ID separate from its display label. Run `node tests/connected.mjs --credentials` from the preview directory for local setup, cancellation, confirmed removal, storage conflicts and hosted sign-out. Verify that filtering out the account cancels confirmation, even when two providers use the same label. Use temporary files and an isolated profile for desktop adapter tests. See the [chooser checks](../experiments/gpui-pods/README.md#connections-screen).

Compare the [GPUI cluster menu](../experiments/gpui-pods/src/live/cluster_dialog.rs) and [React cluster controls](../src/ClusterControls.tsx) with the same profile. Run `node tests/connected.mjs --clusters` from the preview directory. Verify that save retries retain the submitted name and that editing or removing a saved entry keeps the current inventory open. Check switching across sources that share a context name. Confirm that hosted saves survive disconnect without sending local profile commands.

Compare [OIDC recovery](../experiments/gpui-pods/src/live/recovery.rs) with the [React flow](../src/OidcRecovery.tsx). Run `node tests/connected.mjs --recovery` with synthetic profiles in each browser engine. Verify that delayed attempts are cancelled by ID, a save retry never requests another grant and revoked sessions clear cluster data. Use the same context name under distinct sources in selection tests.

Check [port forwarding](../experiments/gpui-pods/README.md#optional-port-forwarding) with opaque resource IDs, reused names, non-TCP ports, lost replies and a disconnected owner. Keep the existing web host’s issued object when opening a listener. Exercise [Pod Files](../experiments/gpui-pods/README.md#optional-pod-files) with operator denial, connection consent, a refreshed Pod generation, hidden names, links, binary data and cancelled reads. Expand a second folder while reading a file. Verify that paging and YAML highlighting use the existing preview and that switching containers clears the [file tree](../experiments/gpui-pods/tests/files.rs). Use synthetic data only. See the [projection tests](../experiments/gpui-pods/tests/local_access.rs).

Exercise [Pod shells](../experiments/gpui-pods/README.md#optional-pod-shells) against synthetic streams. Check the [terminal model](../experiments/gpui-pods/tests/terminal.rs) with split frames, oversized input and terminal control sequences. Check that mouse reports follow the active terminal mode, Shift-drag selects locally and scrollback leaves the remote grid size unchanged. Verify the last line after exit, keyboard focus after switching and closing tabs, session cancellation on identity loss and denial in hosted web and standard builds. Never record real terminal input or output in tests or diagnostics.

Check [workload confirmations](../experiments/gpui-pods/tests/workload_actions.rs) against both kinds in the [workload actions preview](../experiments/gpui-pods/README.md#optional-workload-actions). Cover denied access, permission checks that finish after dismissal, stale watches, invalid replica counts and exact-name deletion. Keep each action scoped to the original object UID. Scale also carries the version returned by the scale subresource.

Use the [optional YAML editor](../experiments/gpui-pods/README.md#optional-yaml-editor) with isolated fixtures. Test the [edit session](../experiments/gpui-pods/tests/yaml_edit.rs) against one-use confirmations, changed previews, conflicts and lost selections. Send interleaved user and server changes and check the original host index when accepting a current value. Test repeated clicks across the transition from Review to Apply. Open the discard dialog during a delayed review. Check keyboard focus, clicks outside the dialog, a no-change reply and the original close request on desktop. Search unsaved text, undo and redo edits, then verify the exact draft sent for review. Check keyboard focus after a match outside the original viewport and highlights on long lines. Review a draft with a duplicate key outside the viewport. Verify the red line number, type at the restored cursor and check the corrected draft on the next review. Verify both the build flag and the host capability. A review can issue a dry run. Check that only **Apply without preview** sends local confirmation and that switching review modes requires a new action. Only a separate Apply action can submit a write. Keep draft text, values and host identifiers out of diagnostics and persistent state.

Mirror resource columns in the [GPUI discovery schema](../experiments/gpui-pods/src/resources.rs) and cover both scoped and cluster-wide behavior in [resource tests](../experiments/gpui-pods/tests/resources.rs). Test with synthetic profiles. Check [namespace selection](../experiments/gpui-pods/tests/namespaces.rs) with denied discovery and while pages are loading. Keep [navigation](../experiments/gpui-pods/src/navigation.rs) bound to discovery IDs and run the Chrome catalog checks after changing focus or filtering. Check [table schemas](../experiments/gpui-pods/tests/schema.rs) before the first snapshot, after filtering and after watch changes. Run the narrow table checks with both long and short names. Verify that Tab reveals offscreen headings, Enter sorts and Shift+Tab returns to the first column.

Compare the [GPUI Flux tree](../experiments/gpui-pods/tests/flux.rs) with the [React projection](../src/fluxGraph.ts). Check cycles, repeated paths, stale ancestors, removed UIDs and denied reads. Run `node tests/connected.mjs --flux` in the preview directory for virtual scrolling, keyboard inspection and cancellation across 10,000 synthetic sources. Use `--flux-timers` for the automatic refresh interval. Run `--flux-stall` to check the 25-second read deadline and recovery on the next refresh.

Test the [Flux graph](../experiments/gpui-pods/tests/flux_graph.rs) against [React groups](../src/graphGroups.ts). Run `--graph` for pan, zoom, filters, nested releases, interruption and inspection of the last Pod in a 10,000-member group. Run `--graph-timers` for automatic refresh. The `--graph-omission` scenario simulates an incomplete graph, cancellation and an expected HTTP 404 for a deleted object.

Exercise [Cluster Info](../experiments/gpui-pods/tests/cluster_info.rs) with partial metrics, expired samples and denied reads. Test the [trend series](../experiments/gpui-pods/tests/history.rs) in both cluster and Pod units. Confirm that switching to Live cancels monitoring reads. Verify both ring and legend navigation with the Chrome Info checks. Check [workload attribution](../experiments/gpui-pods/tests/workload_usage.rs) with same-name replacements, incomplete samples and expired readings. Exercise the Chrome workload checks with denied supporting reads and active scope changes. Keep the GPUI selector and reference tests aligned with [Pod selectors](../src/podSelector.ts) and [Pod references](../src/podReferences.ts). Test live selector changes and verify that the Secret list issues no detail or reveal requests.

Check [route usage](../experiments/gpui-pods/tests/workload_usage/routes.rs) across namespaces and across Services with overlapping selectors. Cover filtered rows and denied reads in Chrome. Compare [combined route matches](../experiments/gpui-pods/tests/workload_usage/route_table.rs) with [React route rows](../src/routeRows.ts). Test sorting, source inspection, interrupted reads and backend scope changes on all three engines. Exercise [Gateway and class membership](../experiments/gpui-pods/tests/workload_usage/parents.rs) with mixed HTTP and gRPC sources, stale rejection reports and manual watches. Verify [autoscaler attribution](../experiments/gpui-pods/tests/workload_usage/autoscaling.rs) against [React target resolution](../src/autoscalerUsage.ts). Exercise shared targets, partial access and live target changes across browser engines.

Test [Node columns and allocation data](../experiments/gpui-pods/tests/nodes.rs) with delayed responses and same-name replacements. Keep [badge rules](../experiments/gpui-pods/src/status.rs) aligned with StatusBadge and the condition handling in Explorer. Keep the [compact row](../experiments/gpui-pods/src/inventory/row.rs) aligned with the shared model. Check [inventory memory](../experiments/gpui-pods/tests/inventory-memory.mjs) after changing it. Check [age labels](../experiments/gpui-pods/src/inventory/age.rs) at unit boundaries. Run the connected browser test with `--idle` to check a static list, a new Pod and the expanded inspector.

Check new GPUI timings with the [four-size benchmark](../experiments/gpui-pods/tests/parity.md#search-and-scroll-check-at-e4cc764). A single-platform capture can establish results only for that platform. Keep timeouts and early exits in the evidence.

When changing [name filtering](../experiments/gpui-pods/src/inventory.rs), compare the visible order, usage maxima, status and width against a full rebuild after each edit. Run the [100,000-Pod search probe](../experiments/gpui-pods/README.md#verify-connected-behavior). Include a namespace change, a live replacement and a search that goes from no results back to several matches.

Run `--anchor` to check the [scrolled resource table](../experiments/gpui-pods/src/inventory/viewport.rs) across browsers. Compare name positions during inserts, deletes, slot reuse and reversed snapshot order. Check that the Containers column gives back space after the last wide Pod disappears. Cover keyboard selection and a changing sort value in the [inventory tests](../experiments/gpui-pods/tests/inventory.rs).

Compare [CronJob projections](../experiments/gpui-pods/tests/calendar.rs) with the [React week calculation](../src/cronWeek.ts). Test both skipped and repeated local hours, missing zones, suspension and unsupported schedules. Exercise the connected calendar with `--calendar` on all three engines.

Compare [Pod inspector fields](../experiments/gpui-pods/tests/pod_page.rs) with [Pod Overview](../src/PodOverview.tsx) and [Pod Configuration](../src/PodConfiguration.tsx). Cover dual-stack bindings, volume references, large volume lists and required versus preferred scheduling rules. Test warning shortcuts and keyboard navigation on narrow screens. Verify [metadata handling](../experiments/gpui-pods/tests/metadata.rs) against the [React inspector](../src/Metadata.tsx). Test large label groups, nested JSON, long values, keyboard scrolling and refresh in each browser engine.

Cover [partial snapshot rejection](../experiments/gpui-pods/tests/snapshot.rs) and cancellation during paging. Use the [Chrome paging comparison](../experiments/gpui-pods/tests/paging.mjs) for list loading changes. The separate Pods benchmark has no live connections. Run the [browser engine checks](../experiments/gpui-pods/tests/engines.mjs) against the synthetic preview. Repeat connected checks with GPUI_ENGINE set to firefox and webkit after changes to the shared view or browser adapter.

For snapshot transport changes, run `cargo test --locked -p kubecmdr-cluster --features snapshot-pages --lib --test watch` and the normal watch tests. Check that the [page encoder](../crates/cluster/src/watch/snapshot.rs) receives only normalized, scoped items. A failed namespace must discard every page. Exercise interruption, retry, subscription replacement and the legacy response path in [stream tests](../src/stream.test.ts) and Chrome. React requests full snapshots even when the server supports pages.

Test [GPUI volume browsing](../experiments/gpui-pods/README.md#optional-volume-browser) against the [React confirmation](../src/VolumeBrowse.tsx) and [file window](../src/VolumeWindow.tsx). Use synthetic volumes. Check that a blocked window creates no Job, that the bound PV and PVC focus one session, and that cleanup warnings remain visible after disconnect. Keep released-volume recovery local and require separate authorization for replacing a stale claim reference.

Compare [GPUI Secret details](../experiments/gpui-pods/src/live/secrets.rs) with [React Secret details](../src/SecretDetails.tsx). Run `node tests/connected.mjs --secrets --timers` from the preview directory using synthetic keys and the test clipboard. Check that opening and scrolling never request values. Verify that only the requested key appears, binary data is labeled, delayed replies after cancellation stay hidden, and rotation preserves focus outside the panel. Keep disclosed text out of logs, errors and persisted state.

The [connected inspector](../experiments/gpui-pods/src/live/details.rs) fetches only the selected object. Keep events scoped to the selected UID, leave core Secrets on the summary path and use the exact host YAML. Compare [React Events](../src/ResourceEvents.tsx) with `node tests/connected.mjs --events` in the preview directory. Verify newest-first Pod events, server order elsewhere and keyboard access to the first and last rows without formatting the entire list. Check the [selection and refresh tests](../experiments/gpui-pods/tests/inspection.rs) when changing how a detail read is bound to the list. Exercise cancellation on close, replacement and connection changes. Check the [shared search controls](../experiments/gpui-pods/src/live/search.rs) in both YAML and Logs. Test keyboard navigation, long lines, case sensitivity and clearing a filter. Copy YAML must always preserve the full host document. Run `node tests/connected.mjs --yaml-copy` to check keyboard copying after a denied clipboard request and cancellation on refresh or focus loss. Keep [YAML syntax colors](../experiments/gpui-pods/src/inspection/syntax.rs) aligned with the [React viewer](../src/Yaml.tsx). Test matches across keys and values, indented block contents, Unicode and the plain-text fallback. Filtered log copies include only matching lines.

The [Pod usage projection](../experiments/gpui-pods/src/inventory/usage.rs) must agree with [React usage validation](../src/usePodUsage.ts) on scope, Pod identity, running containers and sample times. Cover stale batches, missing values and sorting in [usage tests](../experiments/gpui-pods/tests/usage.rs). Keep optional reads independent of the watch. The selected Pod has a separate [metrics history](../experiments/gpui-pods/src/pod_metrics.rs). Exercise the [history limit and gaps](../experiments/gpui-pods/tests/pod_metrics.rs) and verify that leaving Metrics cancels its requests. Limit [Cloud Monitoring](../experiments/gpui-pods/src/live/cloud.rs) to Google selections. Test [one-hour chart ranges](../experiments/gpui-pods/tests/history.rs) and fallback when history is unavailable.

Keep [Pod table](../experiments/gpui-pods/src/table.rs) indicators aligned with [React container cells](../src/PodCells.tsx). Test hover and keyboard focus with a narrow viewport and after scrolling a focused row out of view. Check the [inventory tests](../experiments/gpui-pods/tests/inventory.rs) for missing values and column width changes. Browser tooltips need an explicit font outside the main view.

The [container summaries](../experiments/gpui-pods/src/pod_containers.rs) join container status by name within each role. Store disclosure state separately from the snapshot. Test [expansion and masking](../experiments/gpui-pods/tests/pod_containers.rs) and cover container-specific shortcuts in Chrome. Never resolve a Secret reference to display a Pod environment variable.

The [log viewer](../experiments/gpui-pods/src/live/logs.rs) owns a single Pod log stream while the tab is open. Cover the [rolling tail](../experiments/gpui-pods/tests/pod_logs.rs) with split lines, UTF-8 boundaries and filtered clipboard tests. Run the [log benchmark](../experiments/gpui-pods/tests/log-tail.mjs) on native Rust and WebAssembly after changes to wrapping or filtering. Verify Find navigation, Filter, case sensitivity, clipboard scope, Stop, tab changes and container switches with the [browser suite](../experiments/gpui-pods/tests/connected.mjs).

## Example change

To add a Configuration column, trace the discovered kind through [configuration.rs](../crates/model/src/configuration.rs), `Row.configuration.cells` and [Explorer](../src/Explorer.tsx). Preserve the distinction between absent data and zero. Keep sensitive values out of the model. Reuse [Metadata](../src/Metadata.tsx) for expandable metadata and [ResizeHandle](../src/ResizeHandle.tsx) inside the existing panel sizing context.

```tsx
<ResizeHandle panel="details" />
<button type="button" onClick={refresh} aria-label="Refresh resources">
  <RefreshCw aria-hidden="true" />
</button>
```

Use [shared styles](design-system.md) for layout and controls. Scope feature rules to the component as in [PodFiles.css](../src/PodFiles.css). Check focus order, accessible names, Escape handling, resizing, loading and failures at desktop and narrow browser widths.

## Display timestamps

Use [formatTimestamp](../src/timestamp.ts) for local timestamps. Pass an ISO timestamp or epoch milliseconds. Convert Unix seconds to milliseconds first. Keep the original value for sorting and calculations. In table cells, wrap the formatted text in a `<time>` element with an ISO `dateTime` so the shared table style keeps it on one line. Preserve raw payloads and relative durations.

## Host lifecycle

For a single operation use `request(host, command, expectedType)` from [transport](../src/transport.ts). For a view follow [useRows](../src/useRows.ts). Keep view and query references stable. Use one AbortController per subscription effect, iterate payloads serially and abort on cleanup. Check cancellation after awaits. Treat late projections and stale generations as obsolete. Leave web retries to [stream.ts](../src/stream.ts). Keep native cancellation and browser session expiry covered separately.

## Verification

Keep [development-only dependencies](open-source-policy.md#record-a-license-decision) in tooling and tests. The production builds reject these imports even if the package is marked as a development dependency. Check both `npm run build:web` and `npm run build:desktop` when changing dependencies.

Use synthetic [fixtures](../fixtures) and [fixtureHost](../src/fixtureHost.test-support.ts). Exercise named controls with Testing Library and Vitest, including stale data, denial and cleanup. Follow [SecretDetails tests](../src/SecretDetails.test.tsx) for timed disclosure. Never attach real cluster data.

```sh
npm run typecheck
cargo test --locked -p kubecmdr-model --test parity
npm run build:desktop
npm run build:web
npm test -- --run src/stream.test.ts src/SecretDetails.test.tsx src/desktop.test.ts
npm test -- --run
```

Install the [WASM tools](../README.md#build-the-browser-ui) before building web or running the full suite. Check the same interaction in Tauri and browser sessions with synthetic data. Report untested modes and include sanitized UI evidence.
