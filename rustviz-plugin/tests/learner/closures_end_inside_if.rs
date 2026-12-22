fn save(notes: Vec<String>, later: bool) {
    if later {
        let job = || {
            for note in notes {
                println!("saving {note}");
            }
        };
        job();
        return;
    }
    println!("saving {} now", notes.len());
}

fn main() {
    save(vec![String::from("milk")], true);
}
