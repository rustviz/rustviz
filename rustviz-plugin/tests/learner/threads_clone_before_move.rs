use std::thread;

fn main() {
    let message = String::from("ready");
    let for_thread = message.clone();
    let wait = message.len() > 3;
    let handle = thread::spawn(move || println!("thread: {}", for_thread));
    if wait {
        handle.join().unwrap();
    }
    println!("main: {}", message);
}
