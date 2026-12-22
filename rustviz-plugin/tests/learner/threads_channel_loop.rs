use std::sync::mpsc;
use std::thread;

fn main() {
    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || {
        for n in 1..=3 {
            sender.send(n).unwrap();
        }
    });
    for n in receiver {
        println!("{n}");
    }
    worker.join().unwrap();
}
