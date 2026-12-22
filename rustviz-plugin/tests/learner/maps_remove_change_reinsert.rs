use std::collections::HashMap;

fn main() {
    let mut notes = HashMap::new();
    notes.insert("mon", String::from("gym"));
    for day in ["mon", "tue"] {
        let mut note = match notes.remove(day) {
            Some(old) => old,
            None => String::from("free"),
        };
        note.push_str(", read");
        notes.insert(day, note);
    }
    if let Some(note) = notes.get("tue") {
        println!("{note}");
    }
}
