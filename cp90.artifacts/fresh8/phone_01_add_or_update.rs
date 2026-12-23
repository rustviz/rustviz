use std::collections::HashMap;

fn main() {
    let mut phone_book: HashMap<String, String> = HashMap::new();
    phone_book.insert(String::from("Alice"), String::from("555-1234"));
    phone_book.insert(String::from("Bob"), String::from("555-9876"));

    let entry = phone_book
        .entry(String::from("Alice"))
        .or_insert(String::from("unknown"));
    entry.push_str(" ext. 12");

    let name = String::from("Carol");
    phone_book.entry(name).or_insert(String::from("555-0000"));

    for (name, number) in &phone_book {
        println!("{}: {}", name, number);
    }
}
