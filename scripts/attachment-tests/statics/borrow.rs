use std::sync::atomic::{AtomicUsize, Ordering};
static HITS: AtomicUsize = AtomicUsize::new(0);
static FLAGS: [bool; 3] = [true, true, false];
static CAP: usize = 3;
fn take(_: &usize) {}
fn main() {
    let n = HITS.fetch_add(1, Ordering::Relaxed);
    take(&CAP);
    let f = &FLAGS;
    let count = FLAGS.iter().count();
    assert_eq!(count, f.len());
    drop(n);
}
