use std::sync::{Arc, RwLock};
use std::thread;

fn main() {
    let config = Arc::new(RwLock::new(String::from("debug")));
    let reader = Arc::clone(&config);
    let handle = thread::spawn(move || {
        let mode = reader.read().unwrap();
        println!("reader sees {}", *mode);
    });
    {
        let mut mode = config.write().unwrap();
        mode.push_str("-fast");
    }
    handle.join().unwrap();
    let last = config.read().unwrap();
    println!("{last}");
}
