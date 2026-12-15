//! One permit budget per test executable, shared across concurrent tests.
//! Nested maps reuse their current worker and may take idle permits.
use std::cell::Cell;
use std::sync::{Condvar, Mutex, OnceLock};

static ACTIVE: Mutex<usize> = Mutex::new(0);
static AVAILABLE: Condvar = Condvar::new();
thread_local! { static WORKER: Cell<bool> = const { Cell::new(false) }; }

pub fn limit() -> usize {
    static LIMIT: OnceLock<usize> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::env::var("RV_TEST_WORKERS")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(2, usize::from))
            .max(1)
    })
}

struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        *ACTIVE.lock().unwrap() -= 1;
        AVAILABLE.notify_one();
    }
}

/// Acquire one slot before spawning each worker. Don't queue the rest of
/// a pool if another test is already using the remaining slots.
pub fn run(max: usize, work: impl Fn() + Sync) {
    if max == 0 {
        return;
    }
    let nested = WORKER.get();
    let name = std::thread::current().name().map(str::to_owned);
    std::thread::scope(|scope| {
        for i in usize::from(nested)..max.min(limit()) {
            let mut active = ACTIVE.lock().unwrap();
            if i != 0 && *active >= limit() {
                break;
            }
            while *active >= limit() {
                active = AVAILABLE.wait(active).unwrap();
            }
            *active += 1;
            drop(active);
            let permit = Permit;
            let work = &work;
            let mut builder = std::thread::Builder::new();
            if let Some(name) = &name {
                builder = builder.name(name.clone());
            }
            builder
                .spawn_scoped(scope, move || {
                    let _permit = permit;
                    WORKER.set(true);
                    work();
                })
                .expect("spawn test worker");
        }
        if nested {
            work();
        }
    });
}
