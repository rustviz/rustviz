use std::collections::hash_map::Entry;
use std::collections::HashMap;

fn add_contact(book: &mut HashMap<String, String>, name: String, number: String) -> bool {
    match book.entry(name) {
        Entry::Occupied(entry) => {
            println!("{} already exists", entry.key());
            false
        }
        Entry::Vacant(entry) => {
            entry.insert(number);
            true
        }
    }
}

fn main() {
    let mut book = HashMap::new();
    let name = String::from("Nina");
    let first = add_contact(&mut book, name.clone(), String::from("12345"));
    let second = add_contact(&mut book, name, String::from("67890"));
    println!("first: {}, second: {}", first, second);
    println!("{:?}", book);
}
