use std::collections::HashMap;

fn remove_contact(book: &mut HashMap<String, u32>, name: &str) -> Result<u32, String> {
    match book.remove(name) {
        Some(number) => Ok(number),
        None => Err(format!("no contact named {}", name)),
    }
}

fn main() {
    let mut book: HashMap<String, u32> = HashMap::new();
    book.insert(String::from("Lena"), 4711);

    let names = ["Lena", "Max"];
    for name in names {
        match remove_contact(&mut book, name) {
            Ok(number) => println!("removed {} ({})", name, number),
            Err(message) => println!("error: {}", message),
        }
    }
    println!("book is empty: {}", book.is_empty());
}
