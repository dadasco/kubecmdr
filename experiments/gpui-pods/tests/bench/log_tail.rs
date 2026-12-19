//! Run separately from GPUI to measure only the bounded tail and last-row lookup.
#[allow(dead_code)]
#[path = "../../src/pod_logs.rs"]
mod pod_logs;
#[path = "../../src/text_search.rs"]
mod text_search;

use std::hint::black_box;

#[cfg_attr(target_family = "wasm", unsafe(no_mangle))]
pub extern "C" fn measure(which: usize, steps: usize) -> usize {
    let Some((pattern, count)) = [
        ("a", 8192),
        ("a", 256),
        ("🌱", 2048),
        ("ab\n", 1000),
        ("b", 255),
        ("a", 256),
    ]
    .get(which)
    .copied() else {
        return 0;
    };
    let mut tail = pod_logs::Tail::default();
    tail.wrap(Some(80));
    let mut chunk = pattern.repeat(count);
    if which == 4 {
        // Evict a quarter of one 1 KiB line per step while the other hits stay unchanged.
        tail.append(&format!("needle{}\n", "a".repeat(1017)).repeat(1024));
        tail.filter("NEEDLE");
        chunk.push('\n');
    } else {
        tail.append(&pattern.repeat(1048576 / pattern.len()));
    }
    if which == 5 {
        tail.search("a", false, false);
    }
    for _ in 0..steps {
        tail.append(black_box(&chunk));
        black_box(tail.row(tail.len() - 1));
    }
    tail.len()
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    let mut args = std::env::args()
        .skip(1)
        .map(|arg| arg.parse::<usize>().unwrap());
    let case = args.next().unwrap();
    let steps = args.next().unwrap();
    black_box(measure(case, 5));
    let start = std::time::Instant::now();
    let rows = measure(case, steps);
    println!("{} {}", rows, start.elapsed().as_secs_f64() * 1000.);
}

#[cfg(target_family = "wasm")]
fn main() {}
