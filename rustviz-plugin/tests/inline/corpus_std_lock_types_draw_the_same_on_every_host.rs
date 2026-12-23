use std::sync::{Barrier, Condvar, Mutex, RwLock};

struct Counter {
    hits: Mutex<i32>,
}

fn main() {
    let m = Mutex::new(0);
    let names = Mutex::new(String::from("a"));
    let rw = RwLock::new(1);
    let cv = Condvar::new();
    let b = Barrier::new(1);
    let c = Counter { hits: Mutex::new(2) };
    names.lock().unwrap().push('b');
}
