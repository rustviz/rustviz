use std::sync::mpsc;
use std::thread;

fn main() {
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        for word in ["red", "blue"] {
            let owned = String::from(word);
            tx.send(owned).unwrap();
        }
    });
    let mut got = Vec::new();
    for word in rx {
        got.push(word);
    }
    handle.join().unwrap();
    println!("{:?}", got);
}
