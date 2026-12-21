# GPUI Pods Explorer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build an opt-in Pods explorer for desktop and browser that matches the current React workspace and handles large synthetic inventories efficiently.

**Architecture:** Keep an independent Cargo workspace in `experiments/gpui-pods`. A portable Rust inventory receives ordered fixture frames and exposes sorted identities to a single GPUI view tree. Desktop and web supply startup and layout storage.

**Tech Stack:** GPUI 0.3.0, Rust, kubecmdr-model, single-threaded WebAssembly, wasm-bindgen 0.2.130 and isolated browser tests.

**Spec:** [Approved Pods design](../specs/2026-12-19-gpui-pods-explorer-design.md)

## Global Constraints

- Keep React fully operational until GPUI reaches complete application feature parity. Keep both production builds, profiles, credentials, the performance spike and server routes untouched.
- Equal behavior, defaults, protections and recovery on macOS and Windows. Require evidence on both before merging.
- Synthetic data only. Keep privileged operations unavailable. No changes to server security policy, no external assets, no release packaging.
- Match the current [design system](../../design-system.md) including 14 px typography, 13 px table text, 27 px cells, 28 px controls and 12 px insets.
- Paths below are relative to the experiment. Run Cargo there, with an isolated target directory. Before each local commit review the staged diff and use `git commit -S -m "…" -- <task paths>`.

## Review Focus

1. An old UID deletion must leave a replacement at the same name intact.
2. Late frames and measurements from a previous scope must not populate the active view.
3. Scrolling and reordering must preserve the identity of the selected Pod.
4. Opening the narrow sidebar must leave the saved desktop width intact.
5. A failed inspector refresh must keep its timestamped snapshot visibly stale.

---

### Task 1: Ordered inventory and deterministic fixtures

**Files:** Create `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/fixture.rs`, `src/inventory.rs`, `tests/inventory.rs`.

**Interfaces:** Consume `kubecmdr_model::{Change, Row, resource_row, workload_status}`. Produce `fixture::pod(i: usize, revision: usize) -> Value`, `Inventory::new(generation: u64) -> Self`, `apply(&mut self, sequence: u64, change: Change) -> bool`, `filter(&mut self, query: &str)`, `sort(&mut self, column: Column)`, and `visible: Vec<usize>` indexing stable slots.

- [x] Write `replacement_survives_delete` with `assert_eq!(inv.selected(), None)` after replacement and `assert_eq!(inv.visible.len(), 1)` after the old delete. In `stale_frames` assert rejection of a delta before snapshot, wrong generation and repeated sequence. In `matches_projection` compare sorted UIDs with the existing reducer after seeded mixed changes.
- [x] Run `cargo test --test inventory` and confirm unresolved inventory or failing assertions.
- [x] Implement scoped name lookup, UID selection, incremental sorted insertion and removal, relists, query and Pending filters. Generate 50 namespaces, one to three containers, labels, owner, age and ports. Include namespace, metrics and tab fixtures at the data boundary.
- [x] Run `cargo test --test inventory` and require matching rows and identities.
- [x] Sign the isolated inventory commit.

### Task 2: Shared explorer and interaction

**Files:** Create `src/main.rs`, `src/workspace.rs`, `src/table.rs`, `src/layout.rs`, `src/input.rs`, `src/style.rs`, `build.sh`, `web/`, `tests/layout.rs`, `tests/browser.mjs`.

**Interfaces:** Consume Task 1. Produce `Explorer` implementing `Render`, `Layout::sidebar(&self, width: f32) -> f32`, `Layout::details(&self, height: f32) -> f32` and `Explorer::select(&mut self, slot: usize)`.

- [x] Capture the React fixture at 1200 × 800. In `overlay_is_independent` set overlay width 180 then assert `layout.sidebar(1200.) == 220.` and `layout.details(800.) == 344.`. In browser smoke tests search, clear, select, sort, scroll, resize and check the same selected UID.
- [x] Run `cargo test --test layout` and confirm missing layout API.
- [x] Build the header, navigation, resource and namespace pickers, focused text input, watch status, refresh and virtualized ten-column table. Use isolated preferences, 910 px overlay breakpoint, 16 px divider steps, bounds from ResizeHandle, sticky headings, usage tracks and container tooltips. Provide a clear graphics failure state. Generate separate native and WASM assets with `bash build.sh`.
- [x] Run layout tests, both builds and `node tests/browser.mjs`. Verify selected identity, search, horizontal and vertical scroll and narrow overlay at 390 × 844.
- [x] Sign shared workspace and tests.

### Task 3: Read-only Pod inspector and watch recovery

**Files:** Create `src/inspector.rs`, `src/metrics.rs`, `tests/inspector.rs`. Extend `src/lib.rs`, `src/workspace.rs`, `src/fixture.rs`, `src/table.rs` and browser tests.

**Interfaces:** Consume Task 2 selection. Produce `Inspector::new(pod: &Value, time: u64) -> Self` and `refresh(&mut self, result: Result<&Value, String>, time: u64)`. Bind inspector lifetime to scope and UID.

- [x] In `stale_snapshot` refresh with an error at time 20 after opening at 10 and assert `panel.time == 10 && panel.error.is_some()`. In `late_sample` assert `None` on a mismatched UID and `Some(0)` for a valid zero.
- [x] Run `cargo test --test inspector` and confirm the missing API.
- [x] Implement the resizable bottom inspector, snapshot controls, metadata, Containers, Networking, Storage, Scheduling, Events, Metrics, Logs, unavailable Files and read-only YAML. Include search, copy, previous logs, synthetic GKE history, failure and retry. Implement 15-second table sampling, 30-second inspector readings and cancellable ordered fixture updates.
- [x] Run both test suites and browser scenarios for stale, denied, empty, expired, replacement, manual refresh and context switch. Verify that disabled actions have no operational path.
- [x] Sign inspector and recovery changes.

### Task 4: Matched benchmarks and parity evidence

**Files:** Create `README.md`, `tests/benchmark.mjs`, `tests/parity.md`. Extend the browser harness and isolated fixture exporter.

**Interfaces:** Consume Task 1 fixture snapshots and Task 2 builds. Emit per-case timing and memory records for GPUI and React without modifying production code.

- [x] Implement a failing acceptance check for missing measurements, including `assert.equal(result.updates, 120)`, `assert.ok(result.firstMs < 250)`, `assert.ok(result.searchMs < 100 && result.clearMs < 100)` and `assert.ok(result.streamMs <= 12500)` at 10k.
- [x] Run `node tests/benchmark.mjs` before recording evidence and confirm missing data is reported.
- [ ] Replay identical inputs, clock and 100 ms schedule on both UIs. Compare 1k, 10k, 50k and 100k release runs, three 10k trials, a separate churn run, CPU, peak and steady memory including helpers, cold load, transfer, scroll and backlog. Stop after 90 seconds per case or 5 GiB renderer RSS.
- [ ] Verify desktop and browser screenshots at the spec sizes, input methods, keyboard, accessibility and degraded states. Record gaps by platform, including Windows, macOS, Safari, Chrome and Firefox. Run the existing React builds and tests. Require existing checks and matched behavior before reporting parity.
- [x] Check changed Markdown from the repository root with `node scripts/docs.mjs` and the changed paths. Sign the evidence commit. Leave live integration and any cutover for separate approval.

The [evidence log](../../../experiments/gpui-pods/tests/parity.md) records completed runs and open platform, accessibility and profiling checks.
