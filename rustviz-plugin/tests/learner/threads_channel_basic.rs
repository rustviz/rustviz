use std::sync::mpsc;
use std::thread;

fn main() {
    let (tx, rx) = mpsc::channel();
    let greeting = String::from("hi");
    let handle = thread::spawn(move || {
        tx.send(greeting).unwrap();
        println!("sent");
    });
    let received = rx.recv().unwrap();
    println!("got {received}");
    handle.join().unwrap();
}
