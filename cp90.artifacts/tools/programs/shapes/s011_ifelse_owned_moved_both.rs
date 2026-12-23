fn archive(note: String) {
    println!("archived {note}");
}

fn main() {
    let note = String::from("buy milk");
    let done = note.contains("milk");
    if done {
        archive(note);
    } else {
        println!("open: {note}");
    }
}
