use std::sync::mpsc;

fn main() {
    let (sender, receiver) = mpsc::channel();
    let note = String::from("hello");
    if sender.send(note).is_err() {
        println!("nobody listens");
        return;
    }
    drop(sender);
    while let Ok(text) = receiver.recv() {
        println!("{text}");
    }
}
