# Shared GPUI Pods explorer

Proposed design for the first migration milestone, 19 December 2026. Awaiting maintainer approval.

## Decisions and intent

The maintainer chose one Rust UI for native desktop and browser, starting with Pods. Preserve kubecmdr's current appearance and interactions as closely as possible. Improve memory use and responsiveness at large cluster sizes. Keep React fully operational until GPUI reaches complete application feature parity. Completing Pods alone never triggers a switch.

The proposed first deliverable is an independently launched, high-fidelity Pods explorer with synthetic data on macOS, Windows and browser. It validates the full list and read-only inspection flow before introducing real connections. This boundary, the acceptance targets and the sequencing below are design proposals. Live host integration follows separately. The [performance experiment](../../../spikes/gpui/README.md) remains disposable. Its reduced UI, fixed identities and direct index arithmetic are unsuitable for production.

## Approaches

- Optimizing the existing React view with virtualization and a retained Rust model would address much of the cost with less UI work. It retains TypeScript UI logic.
- Native GPUI plus permanent React web would avoid a WebAssembly UI transition. Each feature would need separate implementations and parity checks indefinitely.
- The selected approach shares GPUI views and Rust state on desktop and web. Platform adapters handle startup, storage, input and transport. This costs a parallel implementation during migration and requires validation of browser graphics, accessibility and payload size. It meets both the Rust and browser goals.

The spike showed that 10,000 synthetic Pods could be explored with 20 rendered rows. It changed data processing and UI complexity together. Recheck performance with full cells and variable object sizes before extrapolating.

## Coexistence and retirement

Build GPUI as a separate opt-in development application in its own Cargo workspace, for example `experiments/gpui-pods`, with an independent lockfile. Use separate output directories and a loopback-only browser preview. Preserve the normal Tauri, local web and hosted web builds, launch commands, URLs, profiles, preferences, update paths and tests. Never embed the GPUI bundle into the current server's normal assets or redirect existing sessions during this phase. Keep React maintained and usable even when the new application fails to build or initialize.

Track parity by workflow and platform against the current React version as it evolves. Record reference screenshots, interaction checks, remaining gaps, access restrictions, failures and recovery. Include all resource types, navigation, configuration and saved layouts, login and renewal, mutations and confirmations, Secrets, Events, logs, metrics, YAML, terminals, Files, forwarding, volume windows, graphs, updates and packaging. Cover desktop, local browser and hosted permissions separately. Every newly implemented capability needs equivalent Windows and macOS behavior, defaults, protections and recovery. Preserve intentional host restrictions and document existing platform differences for review. A missing runner cannot establish parity.

Full parity requires evidence for all applicable workflows, accessibility, supported deployments, performance and release checks, with no silent omissions. Require both native checks and explicit maintainer sign-off on any differences. Plan any change of defaults, migration of preferences, rollback and eventual React removal separately after parity. No removal or automatic cutover is authorized here.

## What the first explorer looks like

Use the [design system](../../design-system.md), [shared CSS](../../../src/app.css), [Explorer](../../../src/Explorer.tsx), [Pod cells](../../../src/PodCells.tsx) and [Pod inspector](../../../src/PodInspector.tsx) as the visual and behavioral references. Capture the React fixture view first at matching viewport, scale, locale, time and fixture state. Preserve each host's existing title bar conventions.

```text
┌ kubecmdr                       Cluster selector ────────────────────┐
│ Resource tree │ Pods     All namespaces ▾    Search   Live   Refresh│
│ Workloads     │ Name ↑   Namespace   Containers   Status   …   Age  │
│   Pods        │ Selected row                                        │
│               │ Other visible rows                                  │
│               ├─────────────────────────────────────────────────────┤
│               │ Pod heading and snapshot controls                   │
│               │ Overview   Containers   Networking   …   YAML       │
│               │ Selected tab contents                               │
└───────────────┴─────────────────────────────────────────────────────┘
```

- Copy the existing wheel mark, charcoal header and sidebar, peach active navigation, light canvas, copper actions, tinted selection edge, text hierarchy, status shapes and labeled icons. Follow the documented 14 px system typography, 13 px table text, 27 px cells, 28 px controls and 12 px insets. Match platform font metrics as closely as available fonts allow. Document browser font differences. Keep benchmarking controls and diagnostics outside the workspace.
- Start in a clearly synthetic cluster with Workloads → Pods active. Keep navigation grouping, collapse, resource search and picker keyboard behavior. Only Pods is an implemented resource. Show unavailable destinations as disabled with an explanation. The cluster picker switches between fixture contexts, never real profiles.
- Support pointer and keyboard resizing, Home and End limits, 16 px arrow-key steps, double-click reset and clamping. Start at 220 px sidebar width and 43% details height. Save only non-sensitive layout preferences in isolated development storage. Keep the narrow overlay independent at the current 910 px breakpoint. Follow the remaining toolbar, touch and narrow layout rules.
- Match the toolbar with single, multiple and all namespace selection, editable name search, watch status and Refresh. Show the resource title in wide mode and the searchable resource picker when collapsed or narrow. Accept manual namespace entry on discovery denial as in [Namespaces](../../../src/Namespaces.tsx). Launch a prefiltered Pending scenario to exercise the incoming workload filter and its clear action. The normal entry has no filter. Keep Cluster → Info out of scope and add no new toolbar controls. Support caret navigation, selection, paste, focus, tab order, keyboard activation, Escape, hover and screen-reader labels. Avoid global key interception. Respect system text input methods.
- Keep sticky sortable columns in order. Name, Namespace, Containers, Status, Restarts, CPU, Memory, Ports, Controlled by and Age. Follow the reference for conditional columns, numeric sort, direction, missing values, tooltips, horizontal scrolling and long text. Preserve container role grouping, status text, time formatting and live usage scales across the entire filtered result. Render unavailable readings as an em dash and measured zero as zero. Ports are descriptive in this milestone.
- Selection opens the inspector below the table. Preserve its heading, snapshot timestamp, independent refresh, maximize, restore, close, resize, tab order and focus behavior. Implement read-only Overview, Containers, Networking, Storage, Scheduling, Events, Metrics, Logs and YAML using synthetic data. Match overview links, expandable metadata and containers, configuration details, event and metrics states, container and previous-log selection, log streaming and search, YAML search and copying. Keep Files visibly unavailable. Leave shell, file access, port forwarding and YAML editing disabled or absent according to capability. Do not simulate successful privileged operations.
- Include two synthetic metrics contexts. Follow [Pod metrics](../../../src/PodMetrics.tsx) for 30-second container readings, trends and refresh. The synthetic GKE context also supplies one hour of [Cloud Monitoring history](../../../src/CloudGraphs.tsx) with chart controls, partial results, denial and fallback. Both streams use fixtures only.
- Test loading, live, watch denied with manual refresh, no resources, no matches, stale data with retry, error, disconnect and session expiry. Preserve readable prior rows on transient failure in the same scope. Clear old data on context change or expiry. Distinguish watch updates to the heading from the explicitly refreshed inspector snapshot.

## Shared state and platform boundaries

Build one GPUI view tree in Rust with a platform-independent state layer. Use platform launch arguments and URL parameters for choosing synthetic scenarios, with identical defaults. Start from the GPUI 0.3.0 API validated by the spike and use single-threaded WebAssembly initially. Keep JavaScript limited to generated bindings and minimal startup. Provide a clear browser failure message if graphics initialization fails. Serve only local assets and validate under the existing content restrictions. Do not require new isolation headers or modify production server policy. Review new dependencies, assets, fonts, licenses and notices under the [intake policy](../../open-source-policy.md) before adoption. Keep the experiment out of release artifacts.

Use a narrow Rust data-source boundary for discovery, namespaces, snapshots and ordered watch frames, usage samples, details and read-only tab data. Implement only a deterministic fixture adapter here. Reuse the portable [model](../../../crates/model/src/lib.rs) and mirror the [host contract](../../../src/host.ts). Do not pull native engine or credential code into WASM. Inject the clock and stream schedule. In a later live milestone, native code will use the existing session-scoped Rust engine and local host. The browser will use the existing authenticated server protocol, cancellation, retry and expiry rules. No cluster credentials enter the browser.

- Own resource state once per active view. Index by namespace and name with UID identity checks, independent of row position. Apply a snapshot before deltas and order by feed sequence within the active subscription and generation. Treat resource versions as opaque. Drop stale results after every asynchronous boundary. Cancel old watches, usage polling, logs and detail requests on scope changes or close.
- Project changes incrementally using the same semantic rules as the existing reducer and row projection. Handle insert, update, removal, replacement with the same name, late deletion with the wrong UID, relist and changes to sort or filter membership. Cache projected values and sorted visible identities. Keep selection bound to the active view and UID through reordering. Hide the inspector when filtering hides the selected Pod and restore it only for the same selected UID when it becomes visible again in that view. Never transfer inspection to a replacement. Reject late queries by revision.
- Preserve [sample validation](../../../src/usePodUsage.ts) including scope, UID, creation time, staleness and container coverage. Poll at the current 15-second interval per scope, prevent overlapping polls and update affected cells and scale maxima on changes and expiry. Refresh relative ages without rebuilding every object. Keep metric failure independent from watch health.
- Virtualize rows with stable identities, predictable height and bounded overscan. Preserve the scroll anchor and focus through updates. Ensure keyboard traversal and assistive access can reach offscreen rows. Avoid full-state serialization, duplicate raw caches and whole-list reprojection on each event. Use bounded queues, coalesced paints and incremental work on the browser main thread. Never discard an ordered state transition to improve a timing result.

## Reference workload

My proposed acceptance workload uses a deterministic 10,000-Pod inventory with 50 namespaces, one to three app containers per Pod, labels, owner references, ports and varying CPU and memory samples. Use the same serialized input fixtures, clock, viewport and event schedule for the two implementations. Start with all namespaces, ascending name order, inspector closed, all applicable columns present. Name Pods by the spike convention and search for `000007` before clearing. Schedule 120 status upserts at 100 ms intervals. Record first visible list after fixture construction, time from query change to visible results, and elapsed time to the last applied and displayed update. Compare steady-state and peak memory separately over the same workload.

Use this mixed inventory for the targets below. Repeat with the simpler spike dataset as a historical comparison only. In separate correctness and stress runs, include changing sort order, dynamic filter membership, insertions, deletions, UID replacement, metric expiry and relists. Record latency and backlog during that churn separately. Use the mixed shape scaled to the other three inventory sizes, with a fixed seed and matching inputs.

## Evidence required

1. Build fixtures common to React and GPUI, including multiple namespaces, identical names across namespaces, multi-container Pods, long names, labels, missing metrics and out-of-order or obsolete data. Keep benchmark fixtures separate from user profiles. Compare incremental output against full projection and React-derived cases for every sort, filter, scope and sample state. Include randomized sequences with reproducible seeds.
2. Run matching screenshots and interaction checks at 1200 × 800, 1440 × 900, around the sidebar breakpoint and at 390 × 844 in browser. Exercise keyboard-only navigation, focus restoration, resizing, high contrast, zoom, accessibility trees and screen readers. Compare side by side for normal, selected, narrow, stale, empty and failed states. Record and resolve meaningful differences in geometry, control placement, clipping, semantics and behavior. Allow documented font rasterization variation.
3. Repeat the 1k, 10k, 50k and 100k scenarios with matched release builds, the same object shapes and equal displayed features. Measure cold launch separately from first list, filter and clear, frame intervals, CPU, memory including helper processes, update backlog and browser transfer size. Report at least three 10k runs, medians, slow cases, sampling boundaries and aborted runs. Retain the spike's 90-second case limit and 5 GiB browser renderer stop for local safety.
4. Proposed targets on the reference M5 Pro at 10k Pods are median first list under 250 ms after fixture construction, search and clear each under 100 ms, and completion within 12.5 seconds for 120 changes spaced 100 ms apart. Require equivalent results from both views, fewer resident bytes than the matched reference, bounded rendered rows, no dropped updates and no retained growth across repeated scope switches. At 100k require completion and correct inspection. Investigate missed targets before expanding scope. Report unsupported environments separately.
5. Verify the default React builds and tests still pass. Run portable Rust tests, GPUI tests, both native builds and browser checks for Chrome, Safari and Firefox. Record supported graphics backends, denied access and recovery. Keep product guides and release notes current when a user-facing milestone ships. No shipment is included here.

## Builder discretion

Choose internal module boundaries, index structures, queue sizes, batching strategy, font and icon loading within policy, and test harnesses. Prefer the least complex implementation that preserves reference behavior and meets the measurements. Do not silently relax parity, permissions, browser support or accessibility to hit a performance target.
