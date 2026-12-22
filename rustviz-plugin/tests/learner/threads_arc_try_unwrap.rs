use std::sync::{Arc, Mutex};
use std::thread;

fn main() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let worker_log = Arc::clone(&log);
    let worker = thread::spawn(move || {
        worker_log.lock().unwrap().push("start");
        worker_log
    });
    let returned = worker.join().unwrap();
    returned.lock().unwrap().push("end");
    drop(returned);
    if let Ok(mutex) = Arc::try_unwrap(log) {
        let entries = mutex.into_inner().unwrap();
        println!("{entries:?}");
    } else {
        println!("still shared");
    }
}
