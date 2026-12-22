use std::thread;

fn save(notes: Vec<String>, in_background: bool) -> usize {
    let count = notes.len();
    if in_background {
        let worker = thread::spawn(move || {
            for note in notes {
                println!("saving {note}");
            }
        });
        worker.join().unwrap();
        return count;
    }
    println!("saving {} now", notes.join(", "));
    count
}

fn main() {
    let notes = vec![String::from("milk"), String::from("rent")];
    let copy = notes.clone();
    println!("{}", save(copy, true) + save(notes, false));
}
