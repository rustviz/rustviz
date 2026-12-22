use std::sync::mpsc::{self, TryRecvError};

fn main() {
    let (tx, rx) = mpsc::channel();
    let job = String::from("print");
    if let Err(failed) = tx.send(job) {
        println!("lost {}", failed.0);
    }
    drop(tx);
    loop {
        match rx.try_recv() {
            Ok(job) => println!("job: {job}"),
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Disconnected) => break,
        }
    }
    println!("done");
}
