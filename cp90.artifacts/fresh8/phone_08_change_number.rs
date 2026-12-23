use std::collections::HashMap;

struct Contact {
    number: String,
    email: Option<String>,
}

fn change_number(book: &mut HashMap<String, Contact>, name: &str, number: String) -> bool {
    if let Some(contact) = book.get_mut(name) {
        contact.number = number;
        return true;
    }
    false
}

fn main() {
    let mut book = HashMap::new();
    let paul = Contact {
        number: String::from("555-1111"),
        email: Some(String::from("paul@example.com")),
    };
    book.insert(String::from("Paul"), paul);

    let new_number = String::from("555-2222");
    let changed = change_number(&mut book, "Paul", new_number);
    println!("changed: {}", changed);

    let contact = &book["Paul"];
    println!("number: {}", contact.number);
    if let Some(email) = &contact.email {
        println!("email: {}", email);
    }
}
