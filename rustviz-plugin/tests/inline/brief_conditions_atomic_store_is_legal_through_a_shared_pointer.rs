use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
fn f(x: Arc<AtomicU32>) -> u32 {
    let r = &x;
    x.store(6, Ordering::SeqCst);
    r.load(Ordering::SeqCst)
}
