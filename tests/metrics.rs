//! Taking a sample must cost next to nothing, since it happens every
//! second whether or not anyone looks.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

use short::metrics::Sampler;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

/// The system's allocator, counting what each thread asks of it.
struct Counting;

// SAFETY: every call goes to the system's allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.set(ALLOCATIONS.get() + 1);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.set(ALLOCATIONS.get() + 1);
        unsafe { System.realloc(p, layout, size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

#[test]
fn a_sample_allocates_nothing() {
    let sampler = Sampler::default();
    let (mut ticker, tally) = (sampler.ticker(), sampler.tally());
    let (before, start) = (ALLOCATIONS.get(), Instant::now());
    for _ in 0..1000 {
        tally.add();
        sampler.tick(&mut ticker);
    }
    let (after, took) = (ALLOCATIONS.get(), start.elapsed());
    println!("{:?} a sample", took / 1000);
    assert!(before > 0, "the count works");
    assert_eq!(after - before, 0);
}
