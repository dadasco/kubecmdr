# How kubecmdr reads a cluster

React uses one [Host interface](src/host.ts). A command returns a reply, a subscription yields frames and evaluation projects objects into table rows. The model runs close to the UI. Kubernetes access stays in Rust on the host.

```mermaid
flowchart TD
  React --> Host
  Host --> Desktop[Tauri commands]
  Host --> Web[Browser adapter]
  Desktop --> Engine
  Web --> Server[Rust server]
  Server --> Engine
  Web --> WASM
  WASM --> Model
  Desktop --> Model
  Engine --> Core[Protocol and sessions]
  Engine --> Cluster
  Engine --> Local[Local profiles]
  Local --> Google
  Server --> Google
  Cluster --> K8s[Kubernetes API]
  Google --> APIs[Google APIs]
```

## Experimental GPUI clients

The [opt-in explorer](experiments/gpui-pods/README.md#connected-preview) shares one Rust view and projected inventory across native and WASM builds. The [native adapter](experiments/gpui-pods/src/live/native.rs) registers a Desktop engine owner and forwards bounded view streams. The [browser bridge](experiments/gpui-pods/live-web/start.ts) uses the existing web host for authentication, stream validation, retry and expiry. The server feature `gpui-ui` adds a separate browser entry point while preserving React at the root.

The connected preview defaults to read-only access. The optional [YAML editor](experiments/gpui-pods/src/live/edit.rs) requires the `yaml-edits` feature and an affirmative host capability. The browser bridge also gates its six edit commands at bundle time. The existing engine owns the editable projection, dry run, conflict reconciliation and one-use review. The [client session](experiments/gpui-pods/src/yaml_edit.rs) binds a preview to the submitted bytes and expires it after five minutes. Selection, watch generation or connection loss disables writes. An identity failure clears the editor. Drafts and undo history stay in memory.

The independent `workload-actions` feature enables the [Deployment and StatefulSet dialogs](experiments/gpui-pods/src/live/actions.rs). Both adapters limit these commands to the existing host protocol. Opening the menu checks each permission. The [confirmation state](experiments/gpui-pods/src/workload_actions.rs) retains the inspected UID, uses the scale subresource version for replica changes and consumes the confirmation on submission. The engine still checks access before a mutation. A missing response leaves the outcome unknown and does not trigger a retry.

The explorer drops the previous watch on a resource or scope switch. A generation and a sequence number reject late packets. A replacement snapshot reconciles selection by namespace, name and UID. The [incoming inventory](experiments/gpui-pods/src/inventory/incoming.rs) builds separately and installs only when the expected count, source generation, resource kind, scope and sequence agree. Desktop and browser GPUI request [compact snapshot pages](crates/cluster/src/watch/snapshot.rs). After validating each Kubernetes response, normalizing Secret summaries and applying the namespace filter, the host keeps encoded pages until every scope succeeds. The existing 60 MiB cumulative budget applies. Each page carries an offset, the total object count and an array of up to 256 objects. Pages target 1 MiB of JSON. A larger object travels alone. The server reserves queue space for watch traffic and caps a blocked page send at 30 seconds.

The GPUI table narrows a name search in place when the new query contains the old query and the status filter is unchanged. The retained rows keep their sort order. Removing rows recomputes visible column summaries. A broader search, a namespace change or a new snapshot rebuilds the matching rows from the inventory.

The [table viewport](experiments/gpui-pods/src/inventory/viewport.rs) remembers up to three identities at the scroll position. It resolves namespace, name and UID against the current inventory, then uses binary search in the sorted list to recover moved rows. A single changing sort value cannot pull the viewport away from two stationary neighbors. The [inventory](experiments/gpui-pods/src/inventory.rs) counts visible Pods by container count to adjust column width without scanning every row during watch updates.

The desktop worker and WebAssembly task [assemble the replacement](experiments/gpui-pods/src/live_protocol/pages.rs) independently of the visible list. A missing page, an unexpected total or a generation change discards the partial inventory. The browser requests pages with `X-Kubecmdr-Snapshot: pages-v1` on resource subscriptions only. Older servers can return a full snapshot, which the browser then transfers to Rust in batches. React keeps the standard full snapshot format. Both clients apply the latest filter and sort at installation. Dropping a subscription cancels remaining work. Connected rows discard the source object after projection. The [table representation](experiments/gpui-pods/src/inventory/row.rs) takes the strings and container indicators needed for display from the shared model. It omits structured port data and stores kind-specific fields separately. The [virtual table](experiments/gpui-pods/src/table.rs) creates labels and focus handles for rendered container indicators only. It tracks the largest visible container count during filtering and expands the column on watch updates. Removing a row releases its allocation. A much smaller replacement snapshot also releases oversized index buffers. [Pod usage polling](experiments/gpui-pods/src/live/usage.rs) starts after the first snapshot and limits concurrent namespace requests to four. It retains only the projected totals and sample time for each row. The [inspector](experiments/gpui-pods/src/inspection.rs) holds a separate snapshot and the host YAML for one selected object. Core Secrets stay on the summary path. Connection, resource, scope, generation, name and UID checks prevent applying stale replies. The browser cancels abandoned inspector requests through the web adapter and the desktop drops their worker tasks. The [container view](experiments/gpui-pods/src/live/containers.rs) uses that snapshot and retains only identifiers for expansion and environment disclosure. It never follows Secret references. The [Pod Metrics tab](experiments/gpui-pods/src/live/metrics.rs) owns a separate request for the selected UID, keeps only the latest container breakdown and caps the local history. Google selections can also request one hour of Pod history through the engine. A separate task handles the cloud refresh interval and stops on a non-retryable error. Opening Pod logs subscribes through the same host for one selected container. The [bounded log buffer](experiments/gpui-pods/src/pod_logs.rs) keeps one row count boundary per matching line and computes wrapped slices for the viewport. Sparse byte offsets speed up Unicode lookup. The [YAML view](experiments/gpui-pods/src/inspection/yaml.rs) and log buffer share a [literal search index](experiments/gpui-pods/src/text_search.rs) that groups UTF-8 matches by byte range and ordinal. Both render highlights for visible rows only. YAML keeps the original document intact and maps filtered rows back to source lines. Its [syntax scanner](experiments/gpui-pods/src/inspection/syntax.rs) runs on first display, keeps only byte ranges and token types, and skips coloring above 262,144 UTF-16 code units or 8,000 styled and unstyled parts. Search runs independently. Log appends update the end of a partial line. Prefix eviction drops expired matches, rebuilding the first line if a match was split. A stream byte offset anchors the current result. Leaving the tab drops its stream and buffer. The synthetic performance harness has a separate entry point and no host adapter.

The [namespace picker](experiments/gpui-pods/src/live/namespaces.rs) owns a temporary paged subscription and drops it when closed. The picker takes only the names from the completed inventory. A separate request identity lets users select a namespace while discovery is still loading.

The [Node table](experiments/gpui-pods/src/inventory/nodes.rs) reads the existing cluster and workload summaries independently every 30 seconds. Only the active Nodes or Info view starts these reads. The host identifies these readings by name. Each poll records the watch sequence to exclude Nodes that appeared or changed identity during a read. A timeout clears only the affected summary.

The [FluxCD tree](experiments/gpui-pods/src/inventory/flux.rs) indexes the summary separately from managed resources. It tracks expansion by path and shares a single branch read per UID, with up to four reads in flight. A matching end frame completes each snapshot. Refresh retains stale rows and requires fresh ancestors before requesting descendants. Collapsing the last path releases its inventory and cancels pending work. The inspector binds to the discovered kind, namespace, name and UID.

The [GPUI dependency graph](experiments/gpui-pods/src/inventory/flux/graph.rs) accepts a graph snapshot only for the requested resource, namespace, name and UID. Each inline release must appear in the latest root inventory. The client shares projected rows, bounds retained child snapshots and indexes cards by column and row for viewport rendering. A partial omission triggers a cancellable details check against the original UID. The browser bridge returns only the outcome of that check to WebAssembly.

The [CronJob calendar](experiments/gpui-pods/src/inventory/calendar.rs) reuses the active inventory and retains schedule, zone and suspension fields for CronJobs only. It groups identical schedules by zone and calculates matches with minute masks against real elapsed hours. Each client reads the same embedded IANA database. The selected hour owns the only expanded list of individual starts. Status updates keep the projection, while a scope change drops it before the next read.

[Workload usage](experiments/gpui-pods/src/inventory/related.rs) uses separate paged watches in the current scope. The Pod projection keeps identity, creation time, running container names, [allocation totals](crates/model/src/allocation.rs), controller UID and the latest numeric readings. Deployment and CronJob totals follow ReplicaSet and Job owner UIDs within each namespace. Both projections must match the view generation and be ready before aggregation. Changes within 100 ms share a table update. Stale watches clear totals and leaving the view drops the supporting subscriptions.

The [selector index](experiments/gpui-pods/src/inventory/related/selectors.rs) chooses one required label per selector using label frequencies within the namespace. It checks every condition on candidates. Selectors without a required value use a namespace scan. Each Pod keeps its label set in one allocation. ConfigMap and Secret views instead retain only deduplicated [typed reference names](experiments/gpui-pods/src/inventory/related/references.rs) for the active kind. A changed selector invalidates its row immediately, even when the object UID stays the same.

[Route usage](experiments/gpui-pods/src/inventory/related/routes.rs) groups identical sets of backend Services and counts a Pod once per group. Filtered HTTPRoute and GRPCRoute tables in a namespace selection derive their supporting scope from the visible backend references. A scope change invalidates pending reads and coalesced updates even if the primary watch generation stays the same. No matching backends means no supporting subscriptions.

[Gateway and class membership](experiments/gpui-pods/src/inventory/related/parents.rs) uses compact cluster-wide route watches. All discovered inputs must be ready before starting the Service and Pod watches. Current rejections apply to the exact Gateway, section and port. Route changes that leave backend membership unchanged skip Pod aggregation. Empty results cancel the supporting watches. A denied watch freezes both layers for manual refresh.

[Autoscaler membership](experiments/gpui-pods/src/inventory/related/autoscaling.rs) uses the same [dependency watches](experiments/gpui-pods/src/live/dependencies.rs) within the selected namespaces. Only known workload APIs can start watches. Each distinct target shares a selector or controller UID set and a single total. Denied lists invalidate only rules that need that workload. References to custom kinds match direct Pod owners without requesting the target.

[GPUI Routes](experiments/gpui-pods/src/live/routes.rs) accepts one projected route snapshot followed by the matching end frame. The [route table](experiments/gpui-pods/src/inventory/related/route_table.rs) indexes up to 64,000 matches and groups them by hostname. Filtering and sorting keep the source, rule, match and host identity. Hosts sharing the same matching rules reuse backend keys and one usage total. Service and Pod watches follow the visible backend scope independently of the snapshot. The source inspector checks the exact discovered route API and uses the source namespace.

[Cluster Info](experiments/gpui-pods/src/live/info.rs) drops the resource watch and keeps one summary per node. The [aggregator](experiments/gpui-pods/src/cluster_info.rs) parses timestamps when readings arrive and updates totals when samples expire. The [trend model](experiments/gpui-pods/src/trends.rs) keeps at most 240 live checks per active view. Missing readings leave gaps. Google history uses a separate one-hour window of minute buckets. Both sources share [chart interaction](experiments/gpui-pods/src/live/graphs.rs). Chart selections open the exact discovered resource across all namespaces. The inventory stores the shared workload status on each row so watch changes update filter membership.

## Sessions and trust

[Core](crates/core/src) defines the wire protocol, registry and session types. The [engine](crates/engine/src) resolves a connection against its session owner before accessing a cluster. The [local host](crates/local/src/host.rs) handles trusted kubeconfig, ADC and desktop OAuth sources with separate desktop and loopback profiles. The OS keychain protects local Google refresh tokens. On macOS and Windows, the [OIDC provider](crates/local/src/oidc/session.rs) shares renewal by file and user while keeping browser login attempts separate for each session. [Credential storage](docs/guides/oidc.md#decide-whether-to-share-tokens) defaults to private records. The [native adapter](crates/local/src/oidc/private.rs) keeps existing macOS Keychain records intact. Windows stores a key per record in Credential Manager and authenticated ciphertext in the profile directory, bound to the profile and record ID. Both hosts share the YAML editor and lock by file across profiles before replacing an eligible kubeconfig. An identity change cancels the affected connections. The host checks a snapshot of the displayed settings before launching browser sign-in. The [Google client](crates/google/src) handles OAuth, GKE discovery and Monitoring calls.

The [server](crates/server/src) embeds the browser build. A local launch link grants access to the profile. Hosted mode uses individual Google sessions and operator allowlists for GKE. Keep session headers, launch URLs, source files and tokens out of logs. The browser holds session credentials in memory. It never needs a kubeconfig to render rows.

## Follow one Secret reveal

1. [SecretDetails](src/SecretDetails.tsx) calls [request](src/transport.ts) with `revealSecret`, the selected object, resource version and key. It expects a `secretValue` reply.
2. [Desktop](src/desktop.ts) invokes `call` through [Tauri](src-tauri/src/commands.rs). [Web](src/web.ts) posts to `/api/v1/call` through [server routes](crates/server/src/routes.rs). Both reach [Engine::call](crates/engine/src/commands.rs).
3. [Cluster::reveal_secret](crates/cluster/src/secrets.rs) uses a fresh authorized GET and verifies kind, namespace, name, UID and version. Only the requested key returns, as UTF-8 or labeled base64. A stale selection needs a refresh.
4. The panel shows one key for up to 30 seconds from the request. Blur, a hidden document, session abort or changed selection or version invalidates the disclosure. Clipboard copies can outlive it. Core Secrets have no YAML, editing or Events tabs.

## Follow a watch

[useRows](src/useRows.ts) requests a view or namespaces via `payloads`. [Engine::subscribe](crates/engine/src/streams.rs) routes these to [watch or watch_namespaces](crates/cluster/src/watch.rs) with cancellation. The initial list provides a snapshot before changes. Kubernetes requires list and watch separately. Without watch access the user can refresh manually. List and watch can return complete Secrets to Rust. The host builds summaries with selected metadata, type and sorted key names, excluding values and annotations before streaming.

Desktop advances a Tauri channel on demand and cancels in cleanup. In the browser, [stream.ts](src/stream.ts) decodes newline-delimited JSON from `/api/v1/subscribe`, skips heartbeats and checks generation, subscription ID, sequence and initial snapshot. Interrupted resource streams mark data stale and retry up to five times with backoff. Session expiry ends access. Effect cleanup aborts the old view.

The shared consumer drops stale frames. It serializes changes through `Host.evaluate` using the native [model](crates/model/src) or its [WASM wrapper](crates/wasm/src/lib.rs). [Configuration](crates/model/src/configuration.rs) builds kind-specific cells for discovered resources such as quotas, autoscalers and Secrets. Missing values and measured zero have different meanings. See [Configuration examples](README.md#configuration).

## Follow a Routes snapshot

[useRoutes](src/useRoutes.ts) requests one snapshot on entry, namespace changes and manual refresh. The [cluster reader](crates/cluster/src/routes.rs) lists discovered routing resources and looks up referenced Gateways. The [route model](crates/model/src/routes.rs) projects matches and hides header values. [Parent evidence](crates/model/src/routes/evidence.rs) keeps controller decisions separate from listener hostname intersections.

[Route rows](src/routeRows.ts) expand rules by match and declared hostname, retaining all parents on the same matcher. [Routes](src/Routes.tsx) filters locally before grouping by hostname and paginating. A partial snapshot keeps readable rules visible. See the [Routes guide](docs/guides/routes.md) for status meanings and scope limits.

## Operations beyond ordinary reads

- [YAML review](docs/guides/yaml-editing.md) uses `get` and `patch` on an eligible existing resource. The browser posts review separately to `/api/v1/yaml/review`. Kubernetes previews with a dry run before an explicit apply. Recheck after an unknown outcome.
- [Pod shells](README.md#pod-shells) bind a TTY to the local owner and connection. Rust checks the Pod UID and container ID before and after the exec upgrade and withholds interactive input until both checks pass. Kubernetes exec has no atomic UID precondition. The fixed startup command may run during a replacement race. Shell streams never retry, and hosted requests are rejected independently of the UI.

- [Pod Files](README.md#pod-files) requires per-connection consent and exec rights. Even fixed utilities run container code. Cancellation stops waiting and cannot guarantee remote termination. Hosted operators must enable editing and Files separately.

## Volume browsing

[Browse Files](README.md#browse-persistent-volumes) gives a separate window access to one verified helper. The [engine](crates/engine/src/volume.rs) scopes an inspection offer to its connection and session, checks local consent or hosted policy and issues a single-use ticket. The child attaches with that ticket. A blocked window does not start a Job.

The [supervisor](crates/cluster/src/volume/session.rs) validates storage, consumer placement and scheduling policy, watches for changes and verifies the admitted Job and its Pod before allowing fixed file operations. A lost watch revokes access. Cleanup checks resource identities before deletion. A deadline, heartbeat watchdog and Job TTL limit abandoned sessions.

[Released volume recovery](crates/cluster/src/volume/session/retained.rs) is local only. It creates a PVC for an explicitly selected retained disk, then tests the PV identity, version, phase, policy and old claim reference in the same patch that saves the original claim details and sets the new reference. The saved annotations are for display. Authorization and cleanup use current Kubernetes objects. The PVC has no cascading Job owner because deleting it under a changed reclaim policy could destroy storage. See [cleanup verification](docs/guides/acceptance.md#verify-volume-cleanup).
