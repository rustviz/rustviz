use std::collections::HashMap;

struct PhoneBook {
    contacts: HashMap<String, String>,
}

impl PhoneBook {
    fn new() -> Self {
        PhoneBook {
            contacts: HashMap::new(),
        }
    }

    fn add(&mut self, name: &str, number: &str) {
        self.contacts.insert(name.to_string(), number.to_string());
    }

    fn lookup(&self, name: &str) -> Option<&String> {
        self.contacts.get(name)
    }
}

fn main() {
    let mut book = PhoneBook::new();
    book.add("Anna", "111");
    book.add("Ben", "222");

    if let Some(number) = book.lookup("Anna") {
        println!("Anna: {}", number);
    }
    book.add("Anna", "333");
    println!("{} entries", book.contacts.len());
}
