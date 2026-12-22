use std::sync::mpsc;
use std::thread;

fn main() {
    let (tx, rx) = mpsc::channel();
    for id in 0..3 {
        let tx = tx.clone();
        thread::spawn(move || {
            let note = format!("worker {id}");
            tx.send(note).unwrap();
        });
    }
    drop(tx);
    let mut count = 0;
    for note in rx {
        println!("{note}");
        count += 1;
    }
    println!("{count} notes");
}
