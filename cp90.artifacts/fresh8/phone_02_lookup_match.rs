use std::collections::HashMap;

fn find_number<'a>(book: &'a HashMap<String, String>, name: &str) -> Option<&'a String> {
    book.get(name)
}

fn main() {
    let mut book = HashMap::new();
    book.insert("Maria".to_string(), "030 1234".to_string());
    book.insert("Jonas".to_string(), "040 5678".to_string());

    let wanted = "Maria";
    match find_number(&book, wanted) {
        Some(number) => println!("{} has the number {}", wanted, number),
        None => println!("{} is not in the book", wanted),
    }

    book.remove("Jonas");
    println!("{} contacts left", book.len());
}
