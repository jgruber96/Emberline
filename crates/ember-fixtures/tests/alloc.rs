//! The counting allocator, held against allocations whose size is known.
//!
//! The memory budgets are only as good as the thing that measures them, so
//! it is measured here. This file is a program of its own with one test,
//! because the counts belong to the whole program: nothing else may be
//! allocating while it measures.

use std::hint::black_box;

use ember_fixtures::alloc::Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MEGABYTE: usize = 1 << 20;

/// What may be allocated on the side while megabytes are measured. Nothing
/// is expected to be, and this is far below what any budget cares about.
const SLACK: usize = 16 * 1024;

/// Whether `measured` is `expected`: not a byte less, and no more than the
/// slack over.
fn is(measured: usize, expected: usize) -> bool {
    (expected..=expected + SLACK).contains(&measured)
}

/// `megabytes` of memory that the compiler has to really ask for: an
/// optimizing build may otherwise see that an allocation is never used and
/// leave it out, and there would be nothing to count.
fn block(megabytes: usize, fill: u8) -> Vec<u8> {
    black_box(vec![fill; megabytes * MEGABYTE])
}

#[test]
fn it_counts_what_is_held_and_remembers_the_most() {
    // What is still held at the end is part of the peak.
    let (kept, peak) = Counting::measure(|| block(1, 7));
    assert!(is(peak, MEGABYTE), "{peak}");

    // What was freed before the end is too.
    let ((), peak) = Counting::measure(|| drop(block(2, 7)));
    assert!(is(peak, 2 * MEGABYTE), "{peak}");

    // One after the other: the larger of the two, not their sum.
    let ((), peak) = Counting::measure(|| {
        drop(block(1, 1));
        drop(block(3, 2));
    });
    assert!(is(peak, 3 * MEGABYTE), "{peak}");

    // Both at once: their sum. What was already held when the measurement
    // began (`kept`) is not counted again.
    let (pair, peak) = Counting::measure(|| (block(1, 1), block(3, 2)));
    assert!(is(peak, 4 * MEGABYTE), "{peak}");
    assert_eq!(kept.len() + pair.0.len() + pair.1.len(), 5 * MEGABYTE);
    drop((kept, pair));

    // Memory asked for already zeroed is counted like any other.
    let (zeroed, peak) = Counting::measure(|| block(1, 0));
    assert!(is(peak, MEGABYTE), "{peak}");
    assert!(zeroed.iter().all(|&byte| byte == 0));
    drop(zeroed);

    // An allocation that is made larger counts what was added.
    let (grown, peak) = Counting::measure(|| {
        let mut bytes = block(1, 1);
        bytes.reserve_exact(MEGABYTE);
        bytes
    });
    assert!(grown.capacity() >= 2 * MEGABYTE);
    assert!(is(peak, grown.capacity()), "{peak}");
    drop(grown);

    // What is given back or freed is no longer counted as held.
    let before = Counting::current();
    let held = || Counting::current().abs_diff(before);
    let mut bytes = block(4, 1);
    assert!(is(held(), 4 * MEGABYTE), "{}", held());
    bytes.truncate(MEGABYTE);
    bytes.shrink_to_fit();
    assert!(bytes.capacity() < 2 * MEGABYTE);
    assert!(is(held(), bytes.capacity()), "{}", held());
    drop(bytes);
    assert!(is(held(), 0), "{}", held());

    // And the peak starts again from what is held when it is reset.
    Counting::reset_peak();
    assert!(is(Counting::peak().abs_diff(Counting::current()), 0));
}
