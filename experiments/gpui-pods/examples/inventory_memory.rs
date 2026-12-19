//! Count outstanding Rust allocation requests in an isolated process, without a renderer.
use gpui_pods::{
    fixture::{Feed, pod},
    inventory::{
        Incoming, Inventory,
        related::{Projection, Selection, Target},
    },
    live_protocol::{Packet, Payload, Watch},
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;
#[global_allocator]
static ALLOC: Counting = Counting;
static BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
fn add(size: usize) {
    let old = BYTES.fetch_add(size, Relaxed);
    PEAK.fetch_max(old.wrapping_add(size), Relaxed);
}
// SAFETY: Each operation delegates to the same System allocator with unmodified
// arguments. The counters never allocate, panic or change returned addresses.
// The default zeroed allocation and reallocation methods use alloc and dealloc.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            add(layout.size())
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        BYTES.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[cfg_attr(target_family = "wasm", wasm_bindgen::prelude::wasm_bindgen)]
pub fn measure(count: usize) -> usize {
    assert!([1000, 10000, 50000, 100000].contains(&count));
    let baseline = BYTES.load(Relaxed);
    const KIND: &str = r#"{"id":"pods","plural":"pods","namespaced":true,"kind":"Pod","group":"","version":"v1","section":"Workloads","watchable":true}"#;
    let kind = serde_json::from_str(KIND).unwrap();
    let mut inv = Inventory::connected(1, kind, Vec::new());
    let change = Feed::new(count).snapshot();
    let input = BYTES.load(Relaxed);
    PEAK.store(input, Relaxed);
    assert!(inv.apply(1, change));
    assert_eq!(inv.visible.len(), count);
    let peak = PEAK.load(Relaxed);
    let retained = BYTES.load(Relaxed);
    assert!(inv.apply(2, Feed::new(1000).snapshot()));
    assert_eq!(inv.visible.len(), 1000);
    let smaller = BYTES.load(Relaxed);
    drop(inv);
    assert_eq!(BYTES.load(Relaxed), baseline);
    // Model receiving only one page of decoded objects at a time. This excludes
    // JavaScript, the engine and transport. Count page construction as well.
    PEAK.store(baseline, Relaxed);
    let kind = serde_json::from_str(KIND).unwrap();
    let mut inv = Inventory::connected(1, kind, Vec::new());
    let mut batch = Incoming::new(1, inv.kind.clone().unwrap(), vec![], count);
    for first in (0..count).step_by(256) {
        let page: Vec<_> = (first..count.min(first + 256)).map(|i| pod(i, 0)).collect();
        assert!(batch.extend(page));
    }
    assert!(Watch::new(1).accept(
        Packet {
            generation: 1,
            sequence: 1,
            payload: Payload::Projected(Box::new(batch))
        },
        &mut inv
    ));
    assert_eq!(inv.visible.len(), count);
    let paged_peak = PEAK.load(Relaxed);
    assert_eq!(BYTES.load(Relaxed), retained);
    drop(inv);
    assert_eq!(BYTES.load(Relaxed), baseline);
    // Same objects, projected as a secondary watch for namespace and selector usage.
    // Only Pods with a running container and Running phase contribute.
    let measure_members = |target| {
        let mode = Projection::Members(target);
        let kind = serde_json::from_str(KIND).unwrap();
        let mut inv = Inventory::projected(1, kind, Vec::new(), mode);
        let mut batch = Incoming::projected(1, inv.kind.clone().unwrap(), vec![], count, mode);
        for first in (0..count).step_by(256) {
            let page: Vec<_> = (first..count.min(first + 256)).map(|i| pod(i, 0)).collect();
            assert!(batch.extend(page));
        }
        assert!(Watch::new(1).accept(
            Packet {
                generation: 1,
                sequence: 1,
                payload: Payload::Projected(Box::new(batch))
            },
            &mut inv
        ));
        let members = inv.related_count();
        assert!(members > count * 8 / 10 && members < count && inv.visible.is_empty());
        let secondary = BYTES.load(Relaxed);
        drop(inv);
        assert_eq!(BYTES.load(Relaxed), baseline);
        (members, secondary - baseline)
    };
    let (members, secondary) = measure_members(Target::Namespace);
    let (labeled, selectors) = measure_members(Target::Select(Selection::Service));
    assert_eq!(labeled, members);
    let result = [
        input - baseline,
        peak - baseline,
        retained - baseline,
        smaller - baseline,
        paged_peak - baseline,
        members,
        secondary,
        selectors,
    ];
    #[cfg(not(target_family = "wasm"))]
    println!(
        "{count} {} {} {} {} {} {} {} {}",
        result[0], result[1], result[2], result[3], result[4], result[5], result[6], result[7]
    );
    #[cfg(target_family = "wasm")]
    for (out, v) in RESULTS.iter().zip(result) {
        out.store(v, Relaxed)
    }
    count
}
#[cfg(target_family = "wasm")]
static RESULTS: [AtomicUsize; 8] = [const { AtomicUsize::new(0) }; 8];
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn result(i: usize) -> usize {
    RESULTS[i].load(Relaxed)
}
fn main() {
    #[cfg(not(target_family = "wasm"))]
    measure(std::env::args().nth(1).unwrap().parse().unwrap());
}
